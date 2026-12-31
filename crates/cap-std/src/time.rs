#[derive(Clone, Copy, Debug)]
pub struct SystemTime(pub(crate) std::time::SystemTime);

impl SystemTime {
    pub fn into_std(self) -> std::time::SystemTime {
        self.0
    }
}
