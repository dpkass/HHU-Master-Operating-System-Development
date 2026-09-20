/*
 * A heap allocator that uses a linked list to manage free memory blocks.
 * It allows for dynamic memory allocation and deallocation.
 *
 * Author: Philipp Oppermann, https://os.phil-opp.com/allocator-designs/
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-13
 */

use core::ptr::null_mut;

use crate::allocator::global::{Locked, align_up};
use alloc::alloc::{GlobalAlloc, Layout};

/// Header of a free block in the list allocator.
struct ListNode {
    /// Size of the memory block
    size: usize,

    /// &'static mut type semantically describes an owned object behind a pointer.
    /// Basically, it’s a Box without a destructor that frees the object at the end of the scope.
    /// Its lifetime is static, meaning it will live for the entire duration of the program.
    /// Of course, this is not true in reality, as we might delete the list node at some point.
    /// But the compiler does not know this.
    next: Option<&'static mut ListNode>,
}

impl ListNode {
    /// Create a new ListNode with the given size and no next node.
    const fn new(size: usize) -> Self {
        ListNode { size, next: None }
    }

    /// Get the start address of the memory block.
    fn start_addr(&self) -> usize {
        self as *const Self as usize
    }

    /// Get the end address of the memory block.
    fn end_addr(&self) -> usize {
        self.start_addr() + self.size
    }
}

/// A linked list allocator that uses a free list to manage memory.
pub struct LinkedListAllocator {
    head: ListNode,
    heap_start: usize,
    heap_end: usize,
}

impl LinkedListAllocator {
    /// Create a new empty linked list allocator.
    pub const fn new() -> LinkedListAllocator {
        LinkedListAllocator {
            head: ListNode::new(0),
            heap_start: 0,
            heap_end: 0,
        }
    }

    /// Initialize the allocator with the heap bounds given in the constructor.
    pub unsafe fn init(&mut self, heap_start: usize, heap_size: usize) {
        self.heap_start = heap_start;
        self.heap_end = heap_start + heap_size;
        unsafe {
            self.add_free_block(heap_start, heap_size);
        }
    }

    /// Adds the given free memory block 'addr' to the front of the free list.
    unsafe fn add_free_block(&mut self, addr: usize, size: usize) {
        let mut node = ListNode::new(size);
        node.next = self.head.next.take();

        let node_ptr = addr as *mut ListNode;
        unsafe {
            node_ptr.write(node);
            self.head.next = Some(&mut *node_ptr);
        }
    }

    /// Search a free block with the given size and alignment and remove it from the list.
    fn find_free_block(
        &mut self,
        size: usize,
        align: usize,
    ) -> Option<(&'static mut ListNode, usize)> {
        let mut current = &mut self.head;

        loop {
            let aligned_start = {
                let block = current.next.as_ref()?;

                match LinkedListAllocator::check_block_for_alloc(block, size, align) {
                    Ok(start) => Some(start),
                    Err(()) => None,
                }
            };

            if let Some(start) = aligned_start {
                let block = current.next.take().unwrap();
                current.next = block.next.take();
                return Some((block, start));
            }

            current = current.next.as_mut().unwrap();
        }
    }

    /// Check if the given block is large enough for an allocation with `size` and `align`.
    fn check_block_for_alloc(block: &ListNode, size: usize, align: usize) -> Result<usize, ()> {
        let aligned_start = align_up(block.start_addr(), align);

        let Some(end) = aligned_start.checked_add(size) else {
            return Err(());
        };
        let Some(remainder) = block.end_addr().checked_sub(end) else {
            return Err(());
        };

        if remainder == 0 || remainder >= size_of::<ListNode>() {
            Ok(aligned_start)
        } else {
            Err(())
        }
    }

    /// Adjust the given layout so that the resulting allocated memory
    /// block is also capable of storing a `ListNode`.
    fn size_align(layout: Layout) -> (usize, usize) {
        let layout = layout
            .align_to(align_of::<ListNode>())
            .expect("adjusting alignment failed")
            .pad_to_align();
        let size = layout.size().max(size_of::<ListNode>());

        (size, layout.align())
    }

    /// Dump the free list for debugging purposes.
    pub fn dump_free_list(&mut self) {
        log::debug!("Linked list allocator:");
        log::debug!("  Free blocks:");

        let mut current = &self.head;
        while let Some(block) = current.next.as_deref() {
            log::debug!(
                "    Block at {:x} with size {}",
                block.start_addr(),
                block.size
            );
            current = block;
        }
    }

    /// Allocate memory of the given size and alignment.
    pub unsafe fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let (size, align) = LinkedListAllocator::size_align(layout);
        let Some((block, start)) = self.find_free_block(size, align) else {
            return null_mut();
        };

        let alloc_end = start + size;
        let remainder_size = block.end_addr() - alloc_end;

        unsafe {
            if remainder_size > 0 {
                self.add_free_block(alloc_end, remainder_size);
            }
        }

        start as *mut u8
    }

    /// Free the memory block at the given pointer with the given layout.
    pub unsafe fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        enum Decision {
            MergePredecessor,
            MergeSuccessor,
            Advance,
        }

        let (size, _) = LinkedListAllocator::size_align(layout);

        let mut prev = &mut self.head;
        let mut start = ptr;
        let mut total_size = size;

        loop {
            let decision = {
                let Some(current) = prev.next.as_deref() else {
                    break;
                };

                if current.end_addr() == ptr as usize {
                    Decision::MergePredecessor
                } else if current.start_addr() == ptr as usize + size {
                    Decision::MergeSuccessor
                } else {
                    Decision::Advance
                }
            };

            match decision {
                Decision::Advance => prev = prev.next.as_mut().unwrap(),
                Decision::MergePredecessor => {
                    let current = prev.next.take().unwrap();
                    prev.next = current.next.take();
                    start = current.start_addr() as *mut u8;
                    total_size += current.size;
                }
                Decision::MergeSuccessor => {
                    let current = prev.next.take().unwrap();
                    prev.next = current.next.take();
                    total_size += current.size;
                }
            }
        }

        unsafe {
            self.add_free_block(start as usize, total_size);
        }
    }
}

// Trait required by the Rust runtime for heap allocations
unsafe impl GlobalAlloc for Locked<LinkedListAllocator> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { self.lock().alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe {
            self.lock().dealloc(ptr, layout);
        }
    }
}
