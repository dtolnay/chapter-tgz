use std::io::{Cursor, Read, Result, Seek};

pub trait IndependentRead: Read + Seek + Sized {
    fn independent_clone(&self) -> Result<Self>;
}

impl<T> IndependentRead for Cursor<T>
where
    T: AsRef<[u8]> + Clone,
{
    fn independent_clone(&self) -> Result<Self> {
        Ok(self.clone())
    }
}
