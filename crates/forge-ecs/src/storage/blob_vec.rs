//! Type-erased, heap-allocated vector for raw component data.

use std::alloc::{Layout, alloc, dealloc, realloc};
use std::ptr::{self, NonNull};

/// A type-erased vector that stores elements of a single (but unknown at compile time) type.
///
/// This is the foundation of columnar component storage. Each column in a `Table` is a `BlobVec`.
pub struct BlobVec {
    /// Pointer to the allocation.
    data: NonNull<u8>,
    /// Size of each element in bytes.
    item_layout: Layout,
    /// Number of elements stored.
    len: usize,
    /// Number of elements that can be stored without reallocating.
    capacity: usize,
    /// Drop function for the element type. `None` for types that don't need drop.
    drop_fn: Option<unsafe fn(*mut u8)>,
}

// SAFETY: BlobVec's data is effectively a Vec of Send+Sync components.
unsafe impl Send for BlobVec {}
unsafe impl Sync for BlobVec {}

/// Returns the `Layout` for an array of `capacity` elements with the given `item_layout`.
/// Panics if the resulting size overflows or violates alignment constraints.
fn array_layout(item_layout: Layout, capacity: usize) -> Layout {
    Layout::from_size_align(item_layout.size() * capacity, item_layout.align())
        .expect("invalid layout")
}

impl BlobVec {
    /// Creates a new `BlobVec` for elements with the given layout and optional drop function.
    ///
    /// # Safety
    /// `drop_fn` must correctly drop a value of the type this BlobVec stores.
    pub unsafe fn new(
        item_layout: Layout,
        drop_fn: Option<unsafe fn(*mut u8)>,
        capacity: usize,
    ) -> Self {
        let capacity = capacity.max(1);
        let data = if item_layout.size() == 0 {
            NonNull::dangling()
        } else {
            let layout = array_layout(item_layout, capacity);
            // SAFETY: `layout` has non-zero size (item_layout.size() > 0 && capacity >= 1),
            // its alignment is valid (inherited from `item_layout`), and we check the returned
            // pointer for null before wrapping it in NonNull.
            let ptr = unsafe { alloc(layout) };
            NonNull::new(ptr).expect("allocation failed")
        };

        Self {
            data,
            item_layout,
            len: 0,
            capacity,
            drop_fn,
        }
    }

    /// Returns a pointer to the slot at `index` (no bounds check).
    ///
    /// # Safety
    /// `index` must be `<= self.capacity`. The slot may be uninitialized.
    #[inline]
    unsafe fn slot(&self, index: usize) -> *mut u8 {
        // SAFETY: caller guarantees `index <= self.capacity`, so the offset
        // stays within the allocation.
        unsafe { self.data.as_ptr().add(index * self.item_layout.size()) }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline]
    pub fn item_layout(&self) -> Layout {
        self.item_layout
    }

    /// Returns a pointer to the element at `index`.
    ///
    /// # Safety
    /// `index` must be less than `len`.
    #[inline]
    pub unsafe fn get_unchecked(&self, index: usize) -> *const u8 {
        debug_assert!(index < self.len);
        // SAFETY: caller guarantees `index < self.len <= self.capacity`.
        unsafe { self.slot(index) }
    }

    /// Returns a mutable pointer to the element at `index`.
    ///
    /// # Safety
    /// `index` must be less than `len`.
    #[inline]
    pub unsafe fn get_unchecked_mut(&mut self, index: usize) -> *mut u8 {
        debug_assert!(index < self.len);
        // SAFETY: caller guarantees `index < self.len <= self.capacity`.
        // Mutability is sound because we hold `&mut self`, so no other borrow
        // into this BlobVec can exist concurrently.
        unsafe { self.slot(index) }
    }

    /// Pushes a value onto the end of the vec.
    ///
    /// # Safety
    /// `value` must point to a valid value of this BlobVec's element type. Ownership is transferred.
    pub unsafe fn push(&mut self, value: *const u8) {
        self.reserve(1);
        let size = self.item_layout.size();
        // SAFETY: `reserve(1)` ensured `self.len < self.capacity`.
        let dst = unsafe { self.slot(self.len) };
        if size > 0 {
            // SAFETY: `value` is valid for reads of `size` bytes per the fn's
            // safety contract; `dst` is a freshly-reserved slot valid for
            // writes of the same size; the regions cannot alias because `dst`
            // is inside our allocation and the caller's value is outside it
            // (ownership is being transferred in, not aliased).
            unsafe { ptr::copy_nonoverlapping(value, dst, size) };
        }
        self.len += 1;
    }

    /// Swap-removes the element at `index`, returning ownership to the caller
    /// by writing it into `out`.
    ///
    /// # Safety
    /// `index` must be less than `len`. `out` must be valid for writes of `item_layout.size()` bytes.
    pub unsafe fn swap_remove_and_forget(&mut self, index: usize, out: *mut u8) {
        debug_assert!(index < self.len);
        let size = self.item_layout.size();
        // SAFETY: `index < self.len <= self.capacity`.
        let src = unsafe { self.slot(index) };
        if size > 0 {
            // SAFETY: `src` points to an initialized element (caller's
            // precondition); `out` is valid for writes of `size` bytes per
            // this fn's contract; allocations are distinct so cannot overlap.
            unsafe { ptr::copy_nonoverlapping(src, out, size) };
        }
        // SAFETY: `index < self.len`, satisfying `swap_with_last`'s contract;
        // the slot at `index` is now uninitialized (forgotten via the copy above).
        unsafe { self.swap_with_last(index) };
    }

    /// Swap-removes the element at `index`, dropping it.
    ///
    /// # Safety
    /// `index` must be less than `len`.
    pub unsafe fn swap_remove_and_drop(&mut self, index: usize) {
        debug_assert!(index < self.len);
        // SAFETY: `index < self.len <= self.capacity`.
        let src = unsafe { self.slot(index) };
        if let Some(drop_fn) = self.drop_fn {
            // SAFETY: `src` points to an initialized element (caller's
            // precondition) of the type `drop_fn` was registered to drop.
            unsafe { drop_fn(src) };
        }
        // SAFETY: `index < self.len`; the slot at `index` is now uninitialized
        // (just dropped above), satisfying `swap_with_last`'s contract.
        unsafe { self.swap_with_last(index) };
    }

    /// Decrements `self.len` and, if `index` was not the last slot, moves the
    /// (formerly) last element into `index`.
    ///
    /// # Safety
    /// - `index < self.len` on entry.
    /// - The slot at `index` must be uninitialized (forgotten or dropped) prior
    ///   to calling — this fn overwrites it without running drop.
    #[inline]
    unsafe fn swap_with_last(&mut self, index: usize) {
        let size = self.item_layout.size();
        self.len -= 1;
        if index < self.len {
            // SAFETY: both slots are in-bounds; `dst` is uninitialized per the
            // caller's contract; `last` points to an initialized element being
            // moved (ownership transfer); the slots are disjoint because
            // `index != self.len`.
            let dst = unsafe { self.slot(index) };
            let last = unsafe { self.slot(self.len) };
            if size > 0 {
                // SAFETY: see above.
                unsafe { ptr::copy_nonoverlapping(last, dst, size) };
            }
        }
    }

    /// Reserves space for at least `additional` more elements.
    pub fn reserve(&mut self, additional: usize) {
        let required = self.len + additional;
        if required <= self.capacity {
            return;
        }
        self.grow(required);
    }

    fn grow(&mut self, min_capacity: usize) {
        let new_capacity = min_capacity.next_power_of_two().max(4);
        let size = self.item_layout.size();
        if size == 0 {
            self.capacity = new_capacity;
            return;
        }
        let old_layout = array_layout(self.item_layout, self.capacity);
        let new_size = size * new_capacity;
        // SAFETY: `self.data` was allocated via `alloc` in `new()` (or by a
        // previous `realloc` in this function) with the same alignment as
        // `old_layout`; `new_size > 0` because both `size` and `new_capacity`
        // are non-zero (the ZST path above returned early). Null-check the
        // result before wrapping in NonNull.
        let new_ptr = unsafe { realloc(self.data.as_ptr(), old_layout, new_size) };
        self.data = NonNull::new(new_ptr).expect("reallocation failed");
        self.capacity = new_capacity;
    }

    /// Clears all elements, dropping each one.
    pub fn clear(&mut self) {
        if let Some(drop_fn) = self.drop_fn {
            for i in 0..self.len {
                // SAFETY: `i < self.len <= self.capacity` and the slot is an
                // initialized element of the type `drop_fn` was registered for.
                unsafe { drop_fn(self.slot(i)) };
            }
        }
        self.len = 0;
    }

    /// Returns a raw pointer to the underlying data.
    #[inline]
    pub fn as_ptr(&self) -> *const u8 {
        self.data.as_ptr()
    }

    /// Returns a mutable raw pointer to the underlying data.
    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.data.as_ptr()
    }

    /// Initializes an element at the given index without dropping the previous value.
    ///
    /// # Safety
    /// - `index` must be less than `capacity`.
    /// - The slot at `index` must be uninitialized or already forgotten.
    /// - `value` must point to a valid value.
    pub unsafe fn initialize_unchecked(&mut self, index: usize, value: *const u8) {
        debug_assert!(index < self.capacity);
        let size = self.item_layout.size();
        // SAFETY: caller guarantees `index < self.capacity`.
        let dst = unsafe { self.slot(index) };
        if size > 0 {
            // SAFETY: `value` is valid for reads of `size` bytes (caller's
            // contract); `dst` is uninitialized-or-forgotten per the caller's
            // contract, so no drop is skipped; source and destination do not
            // overlap (caller's `value` is outside this allocation).
            unsafe { ptr::copy_nonoverlapping(value, dst, size) };
        }
        if index >= self.len {
            self.len = index + 1;
        }
    }

    /// Replaces an element at the given index, dropping the old value.
    ///
    /// # Safety
    /// - `index` must be less than `len`.
    /// - `value` must point to a valid value.
    pub unsafe fn replace_unchecked(&mut self, index: usize, value: *const u8) {
        debug_assert!(index < self.len);
        let size = self.item_layout.size();
        // SAFETY: caller guarantees `index < self.len <= self.capacity`.
        let dst = unsafe { self.slot(index) };
        if let Some(drop_fn) = self.drop_fn {
            // SAFETY: `dst` points to an initialized element of the type
            // `drop_fn` was registered to drop (invariant of self.len).
            unsafe { drop_fn(dst) };
        }
        if size > 0 {
            // SAFETY: `value` is valid for reads of `size` bytes (caller's
            // contract); `dst` is now uninitialized (just dropped) and valid
            // for writes; source and destination do not overlap (caller's
            // `value` is outside this allocation).
            unsafe { ptr::copy_nonoverlapping(value, dst, size) };
        }
    }
}

impl Drop for BlobVec {
    fn drop(&mut self) {
        self.clear();
        let size = self.item_layout.size();
        if size > 0 && self.capacity > 0 {
            let layout = array_layout(self.item_layout, self.capacity);
            // SAFETY: `self.data` was allocated by `alloc`/`realloc` with a
            // layout equivalent to `layout` (same size*capacity, same
            // alignment). `clear()` above dropped all elements so none of the
            // storage is still in use.
            unsafe { dealloc(self.data.as_ptr(), layout) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blob_vec_push_and_get() {
        unsafe fn drop_u32(ptr: *mut u8) {
            unsafe { ptr::drop_in_place(ptr as *mut u32) };
        }

        let layout = Layout::new::<u32>();
        let mut vec = unsafe { BlobVec::new(layout, Some(drop_u32), 4) };

        let values = [1u32, 2, 3, 42];
        for val in &values {
            unsafe { vec.push(val as *const u32 as *const u8) };
        }

        assert_eq!(vec.len(), 4);

        for (i, expected) in values.iter().enumerate() {
            let ptr = unsafe { vec.get_unchecked(i) } as *const u32;
            assert_eq!(unsafe { *ptr }, *expected);
        }
    }

    #[test]
    fn test_blob_vec_swap_remove() {
        let layout = Layout::new::<u32>();
        let mut vec = unsafe { BlobVec::new(layout, None, 4) };

        let values = [10u32, 20, 30, 40];
        for val in &values {
            unsafe { vec.push(val as *const u32 as *const u8) };
        }

        let mut removed = 0u32;
        unsafe { vec.swap_remove_and_forget(1, &mut removed as *mut u32 as *mut u8) };
        assert_eq!(removed, 20);
        assert_eq!(vec.len(), 3);

        // Element at index 1 should now be 40 (swapped from last).
        let ptr = unsafe { vec.get_unchecked(1) } as *const u32;
        assert_eq!(unsafe { *ptr }, 40);
    }
}
