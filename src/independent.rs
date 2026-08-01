use std::io::{self, Cursor, Read, Seek};

pub trait IndependentRead: Read + Seek + Sized {
    fn independent_clone(&self) -> io::Result<Self>;
}

impl<T> IndependentRead for Cursor<T>
where
    T: AsRef<[u8]> + Clone,
{
    fn independent_clone(&self) -> io::Result<Self> {
        Ok(self.clone())
    }
}
