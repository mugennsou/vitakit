//! The GPU's own memory.

use std::{ffi, ptr};

use vitasdk_sys::*;

/// The system only hands out multiples of this size.
const BLOCK_GRANULARITY: u32 = 256 * 1024;

/// A block of memory. The GPU must be done with it when it is dropped.
pub struct VideoMemory {
    block: SceUID,
    address: *mut ffi::c_void,
}

impl VideoMemory {
    pub fn allocate(size: u32) -> anyhow::Result<Self> {
        let size = size.next_multiple_of(BLOCK_GRANULARITY);

        let block = unsafe {
            sceKernelAllocMemBlock(
                c"vitakit-gxm".as_ptr(),
                SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW,
                size,
                ptr::null_mut(),
            )
        };
        crate::check("sceKernelAllocMemBlock", block)?;

        let mut memory = Self {
            block,
            address: ptr::null_mut(),
        };
        crate::check("sceKernelGetMemBlockBase", unsafe {
            sceKernelGetMemBlockBase(block, &mut memory.address)
        })?;

        // The GPU can only use memory that is mapped for it, even its own.
        crate::check("sceGxmMapMemory", unsafe {
            sceGxmMapMemory(memory.address, size, SCE_GXM_MEMORY_ATTRIB_RW)
        })?;

        Ok(memory)
    }

    pub fn address(&self) -> *mut ffi::c_void {
        self.address
    }
}

impl Drop for VideoMemory {
    fn drop(&mut self) {
        unsafe {
            sceGxmUnmapMemory(self.address);
            sceKernelFreeMemBlock(self.block);
        }
    }
}
