//! Memory that the GPU can use.

use std::{ffi, ptr};

use vitasdk_sys::*;

/// What a block of memory is for. The system treats each kind differently.
pub enum MemoryKind {
    /// Pictures, in the GPU's own memory.
    Pixels,
    /// Everything else that the GPU reads and writes, in main memory.
    Data,
    /// The code of vertex shaders, in main memory.
    VertexCode,
    /// The code of fragment shaders, in main memory.
    FragmentCode,
}

/// A block of memory. It stays until [`Self::free`] is called or the app ends.
pub struct GpuMemory {
    block: SceUID,
    pub address: *mut ffi::c_void,
    pub size: u32,
    /// Where the GPU finds shader code. It is 0 for the other kinds.
    pub code_offset: u32,
}

impl GpuMemory {
    pub fn allocate(kind: MemoryKind, size: u32) -> anyhow::Result<Self> {
        // The system only hands out multiples of the second number.
        let (block_type, granularity) = match kind {
            MemoryKind::Pixels => (SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, 256 * 1024),
            _ => (SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, 4 * 1024),
        };
        let size = size.next_multiple_of(granularity);

        let mut address = ptr::null_mut();
        let mut code_offset = 0;
        let block;
        unsafe {
            let name = c"vitakit-gxm".as_ptr();
            block = sceKernelAllocMemBlock(name, block_type, size, ptr::null_mut());
            crate::check("sceKernelAllocMemBlock", block)?;
            crate::check(
                "sceKernelGetMemBlockBase",
                sceKernelGetMemBlockBase(block, &mut address),
            )?;

            // The GPU can only use memory that is mapped for it, even its own.
            let mapped = match kind {
                MemoryKind::VertexCode => {
                    sceGxmMapVertexUsseMemory(address, size, &mut code_offset)
                }
                MemoryKind::FragmentCode => {
                    sceGxmMapFragmentUsseMemory(address, size, &mut code_offset)
                }
                _ => sceGxmMapMemory(address, size, SCE_GXM_MEMORY_ATTRIB_RW),
            };
            crate::check("mapping memory for the GPU", mapped)?;
        }

        Ok(Self {
            block,
            address,
            size,
            code_offset,
        })
    }

    /// Copies values to the start of the block. The GPU must not be reading it.
    pub fn write<Value: Copy>(&mut self, values: &[Value]) {
        self.write_at(0, values);
    }

    /// Copies values to the block, `start` bytes from its start. The GPU must not be reading
    /// that part.
    pub fn write_at<Value: Copy>(&mut self, start: usize, values: &[Value]) {
        assert!(start + size_of_val(values) <= self.size as usize);

        unsafe {
            let target = self.address.byte_add(start);
            ptr::copy_nonoverlapping(values.as_ptr(), target.cast(), values.len());
        }
    }

    /// Gives the memory back. It must not hold shader code, and the GPU must not use it anymore.
    pub fn free(self) -> anyhow::Result<()> {
        crate::check("sceGxmUnmapMemory", unsafe {
            sceGxmUnmapMemory(self.address)
        })?;

        crate::check("sceKernelFreeMemBlock", unsafe {
            sceKernelFreeMemBlock(self.block)
        })
    }
}
