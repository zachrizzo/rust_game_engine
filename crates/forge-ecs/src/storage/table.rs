//! Columnar SoA table storage for archetype component data.

use std::alloc::Layout;
use std::collections::HashMap;

use crate::change_detection::{ComponentTicks, Tick};
use crate::component::ComponentId;
use crate::storage::blob_vec::BlobVec;

/// A column of component data within a Table, storing both the data and change ticks.
pub struct Column {
    data: BlobVec,
    ticks: Vec<ComponentTicks>,
}

impl Column {
    /// Creates a new column.
    ///
    /// # Safety
    /// `drop_fn` must correctly drop a value of the type this column stores.
    pub unsafe fn new(
        item_layout: Layout,
        drop_fn: Option<unsafe fn(*mut u8)>,
        capacity: usize,
    ) -> Self {
        Self {
            // SAFETY: the caller's contract ("`drop_fn` correctly drops a
            // value of this column's component type") is forwarded verbatim
            // to `BlobVec::new`.
            data: unsafe { BlobVec::new(item_layout, drop_fn, capacity) },
            ticks: Vec::with_capacity(capacity),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Gets a pointer to the component data at `row`.
    ///
    /// # Safety
    /// `row` must be a valid index.
    #[inline]
    pub unsafe fn get_data_unchecked(&self, row: usize) -> *const u8 {
        // SAFETY: caller guarantees `row < self.len()`; forwarded to BlobVec.
        unsafe { self.data.get_unchecked(row) }
    }

    /// Gets a mutable pointer to the component data at `row`.
    ///
    /// # Safety
    /// `row` must be a valid index.
    #[inline]
    pub unsafe fn get_data_unchecked_mut(&mut self, row: usize) -> *mut u8 {
        // SAFETY: caller guarantees `row < self.len()`; forwarded to BlobVec.
        // The `&mut self` receiver upholds exclusive-access for the returned ptr.
        unsafe { self.data.get_unchecked_mut(row) }
    }

    /// Gets the ticks for a row.
    pub fn get_ticks(&self, row: usize) -> Option<&ComponentTicks> {
        self.ticks.get(row)
    }

    /// Gets mutable ticks for a row.
    pub fn get_ticks_mut(&mut self, row: usize) -> Option<&mut ComponentTicks> {
        self.ticks.get_mut(row)
    }

    /// Pushes a new component value and its ticks.
    ///
    /// # Safety
    /// `value` must point to a valid value of this column's component type.
    pub unsafe fn push(&mut self, value: *const u8, ticks: ComponentTicks) {
        // SAFETY: caller guarantees `value` points to a valid instance of this
        // column's component type; forwarded verbatim to `BlobVec::push`.
        unsafe { self.data.push(value) };
        self.ticks.push(ticks);
    }

    /// Swap-removes a row, returning the data to `out` and the ticks.
    ///
    /// # Safety
    /// `row` must be a valid index. `out` must be valid for writes.
    pub unsafe fn swap_remove_and_forget(&mut self, row: usize, out: *mut u8) -> ComponentTicks {
        // SAFETY: caller guarantees `row` is valid and `out` is valid for
        // writes of the component's size; forwarded to BlobVec. The matching
        // `self.ticks.swap_remove` keeps the two parallel arrays in sync.
        unsafe { self.data.swap_remove_and_forget(row, out) };
        self.ticks.swap_remove(row)
    }

    /// Swap-removes a row, dropping the data.
    ///
    /// # Safety
    /// `row` must be a valid index.
    pub unsafe fn swap_remove_and_drop(&mut self, row: usize) {
        // SAFETY: caller guarantees `row` is valid; forwarded to BlobVec.
        // The matching `self.ticks.swap_remove` keeps the two arrays in sync.
        unsafe { self.data.swap_remove_and_drop(row) };
        self.ticks.swap_remove(row);
    }

    /// Replaces a component value at the given row.
    ///
    /// # Safety
    /// `row` must be a valid index. `value` must point to a valid value.
    pub unsafe fn replace(&mut self, row: usize, value: *const u8, change_tick: Tick) {
        // SAFETY: caller guarantees `row` is valid and `value` points to a
        // valid instance of this column's component type; forwarded to
        // `BlobVec::replace_unchecked`. The ticks entry is updated only if
        // it exists — missing ticks indicate a parallel-array drift bug in
        // a caller but cannot cause UB here.
        unsafe { self.data.replace_unchecked(row, value) };
        if let Some(ticks) = self.ticks.get_mut(row) {
            ticks.set_changed(change_tick);
        }
    }

    /// Returns the raw data blob.
    pub fn data(&self) -> &BlobVec {
        &self.data
    }

    /// Returns the ticks slice.
    pub fn ticks_slice(&self) -> &[ComponentTicks] {
        &self.ticks
    }
}

/// A unique identifier for a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TableId(pub(crate) usize);

/// A table storing columns of component data in SoA (Structure of Arrays) layout.
/// Each row corresponds to one entity.
pub struct Table {
    columns: HashMap<ComponentId, Column>,
    /// Number of rows (entities) in this table.
    len: usize,
}

impl Table {
    pub fn new(_capacity: usize) -> Self {
        Self {
            columns: HashMap::new(),
            len: 0,
        }
    }

    /// Adds a column for a component type.
    ///
    /// # Safety
    /// The layout and drop_fn must match the component type.
    pub unsafe fn add_column(
        &mut self,
        component_id: ComponentId,
        item_layout: Layout,
        drop_fn: Option<unsafe fn(*mut u8)>,
    ) {
        // SAFETY: caller's contract ("`drop_fn` correctly drops values of this
        // component type") is forwarded verbatim to `Column::new`.
        let col = unsafe { Column::new(item_layout, drop_fn, 4) };
        self.columns.insert(component_id, col);
    }

    /// Returns the number of rows.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Gets a reference to a column.
    #[inline]
    pub fn get_column(&self, component_id: ComponentId) -> Option<&Column> {
        self.columns.get(&component_id)
    }

    /// Gets a mutable reference to a column.
    #[inline]
    pub fn get_column_mut(&mut self, component_id: ComponentId) -> Option<&mut Column> {
        self.columns.get_mut(&component_id)
    }

    /// Returns true if this table has a column for the component.
    #[inline]
    pub fn has_column(&self, component_id: ComponentId) -> bool {
        self.columns.contains_key(&component_id)
    }

    /// Allocates a new row, returning the row index. Columns are not yet initialized.
    pub fn allocate_row(&mut self) -> usize {
        let row = self.len;
        self.len += 1;
        row
    }

    /// Decrements the row count (called after swap-remove on all columns).
    pub fn decrement_len(&mut self) {
        debug_assert!(self.len > 0);
        self.len -= 1;
    }

    /// Returns an iterator over (ComponentId, &Column).
    pub fn columns(&self) -> impl Iterator<Item = (&ComponentId, &Column)> {
        self.columns.iter()
    }

    /// Returns an iterator over component IDs in this table.
    pub fn component_ids(&self) -> impl Iterator<Item = ComponentId> + '_ {
        self.columns.keys().copied()
    }
}
