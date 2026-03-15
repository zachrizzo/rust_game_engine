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
            let array_layout =
                Layout::from_size_align(item_layout.size() * capacity, item_layout.align())
                    .expect("invalid layout");
            let ptr = unsafe { alloc(array_layout) };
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
        unsafe { self.data.as_ptr().add(index * self.item_layout.size()) }
    }

    /// Returns a mutable pointer to the element at `index`.
    ///
    /// # Safety
    /// `index` must be less than `len`.
    #[inline]
    pub unsafe fn get_unchecked_mut(&mut self, index: usize) -> *mut u8 {
        debug_assert!(index < self.len);
        unsafe { self.data.as_ptr().add(index * self.item_layout.size()) }
    }

    /// Pushes a value onto the end of the vec.
    ///
    /// # Safety
    /// `value` must point to a valid value of this BlobVec's element type. Ownership is transferred.
    pub unsafe fn push(&mut self, value: *const u8) {
        self.reserve(1);
        let dst = unsafe { self.data.as_ptr().add(self.len * self.item_layout.size()) };
        if self.item_layout.size() > 0 {
            unsafe { ptr::copy_nonoverlapping(value, dst, self.item_layout.size()) };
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
        let src = unsafe { self.data.as_ptr().add(index * size) };
        // Copy the removed element out.
        if size > 0 {
            unsafe { ptr::copy_nonoverlapping(src, out, size) };
        }
        // If not the last element, swap with the last.
        self.len -= 1;
        if index < self.len {
            let last = unsafe { self.data.as_ptr().add(self.len * size) };
            if size > 0 {
                unsafe { ptr::copy_nonoverlapping(last, src, size) };
            }
        }
    }

    /// Swap-removes the element at `index`, dropping it.
    ///
    /// # Safety
    /// `index` must be less than `len`.
    pub unsafe fn swap_remove_and_drop(&mut self, index: usize) {
        debug_assert!(index < self.len);
        let size = self.item_layout.size();
        let src = unsafe { self.data.as_ptr().add(index * size) };

        // Drop the removed element.
        if let Some(drop_fn) = self.drop_fn {
            unsafe { drop_fn(src) };
        }

        // If not the last element, swap with the last.
        self.len -= 1;
        if index < self.len {
            let last = unsafe { self.data.as_ptr().add(self.len * size) };
            if size > 0 {
                unsafe { ptr::copy_nonoverlapping(last, src, size) };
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
        let old_layout = Layout::from_size_align(size * self.capacity, self.item_layout.align())
            .expect("invalid layout");
        let new_size = size * new_capacity;
        let new_ptr = unsafe { realloc(self.data.as_ptr(), old_layout, new_size) };
        self.data = NonNull::new(new_ptr).expect("reallocation failed");
        self.capacity = new_capacity;
    }

    /// Clears all elements, dropping each one.
    pub fn clear(&mut self) {
        if let Some(drop_fn) = self.drop_fn {
            let size = self.item_layout.size();
            for i in 0..self.len {
                let ptr = unsafe { self.data.as_ptr().add(i * size) };
                unsafe { drop_fn(ptr) };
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
        let dst = unsafe { self.data.as_ptr().add(index * size) };
        if size > 0 {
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
        let dst = unsafe { self.data.as_ptr().add(index * size) };
        if let Some(drop_fn) = self.drop_fn {
            unsafe { drop_fn(dst) };
        }
        if size > 0 {
            unsafe { ptr::copy_nonoverlapping(value, dst, size) };
        }
    }
}

impl Drop for BlobVec {
    fn drop(&mut self) {
        self.clear();
        let size = self.item_layout.size();
        if size > 0 && self.capacity > 0 {
            let layout = Layout::from_size_align(size * self.capacity, self.item_layout.align())
                .expect("invalid layout");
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
