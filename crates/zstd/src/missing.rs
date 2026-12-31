use std::io::{Error, ErrorKind, Result};

fn missing<T>() -> Result<T> {
    Err(Error::new(
        ErrorKind::Unsupported,
        "there is no zstd on the Vita",
    ))
}

pub mod bulk {
    use std::io::Result;

    use super::{missing, zstd_safe::CParameter};

    pub struct Compressor;

    impl Compressor {
        pub fn new(_: i32) -> Result<Self> {
            missing()
        }

        pub fn set_parameter(&mut self, _: CParameter) -> Result<()> {
            missing()
        }

        pub fn compress(&mut self, _: &[u8]) -> Result<Vec<u8>> {
            missing()
        }
    }

    pub struct Decompressor;

    impl Decompressor {
        pub fn new() -> Result<Self> {
            missing()
        }

        pub fn decompress_to_buffer(&mut self, _: &[u8], _: &mut Vec<u8>) -> Result<usize> {
            missing()
        }
    }
}

pub mod stream {
    pub mod read {
        use std::{
            io::{BufRead, Read, Result},
            marker::PhantomData,
        };

        use crate::missing::missing;

        pub struct Decoder<'a, R>(PhantomData<(&'a (), R)>);

        impl<'a, R: BufRead> Decoder<'a, R> {
            pub fn with_buffer(_: R) -> Result<Self> {
                missing()
            }

            pub fn with_ref_prefix<'b: 'a>(_: R, _: &'b [u8]) -> Result<Self> {
                missing()
            }

            pub fn single_frame(self) -> Self {
                self
            }

            pub fn window_log_max(&mut self, _: u32) -> Result<()> {
                missing()
            }
        }

        impl<R: BufRead> Read for Decoder<'_, R> {
            fn read(&mut self, _: &mut [u8]) -> Result<usize> {
                missing()
            }
        }
    }

    pub mod write {
        use std::{
            io::{Result, Write},
            marker::PhantomData,
        };

        use crate::missing::missing;

        pub struct Encoder<'a, W>(PhantomData<(&'a (), W)>);

        impl<'a, W: Write> Encoder<'a, W> {
            pub fn with_ref_prefix<'b: 'a>(_: W, _: i32, _: &'b [u8]) -> Result<Self> {
                missing()
            }

            pub fn long_distance_matching(&mut self, _: bool) -> Result<()> {
                missing()
            }

            pub fn window_log(&mut self, _: u32) -> Result<()> {
                missing()
            }

            pub fn set_pledged_src_size(&mut self, _: Option<u64>) -> Result<()> {
                missing()
            }

            pub fn finish(self) -> Result<W> {
                missing()
            }
        }

        impl<W: Write> Write for Encoder<'_, W> {
            fn write(&mut self, _: &[u8]) -> Result<usize> {
                missing()
            }

            fn flush(&mut self) -> Result<()> {
                missing()
            }
        }
    }
}

pub mod zstd_safe {
    pub enum CParameter {
        WindowLog(u32),
    }

    pub fn get_frame_content_size(_: &[u8]) -> Result<Option<u64>, ()> {
        Err(())
    }

    pub fn find_frame_compressed_size(_: &[u8]) -> Result<usize, ()> {
        Err(())
    }
}
