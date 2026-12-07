use std::convert::TryInto;

use crate::bind::bind::{BindError, Binder, StringBindError};
use crate::mem::{MemGrow, MemOffset, MemRead, MemWrite};

pub struct Bytes<const SIZE: usize, Buf: MemRead> {
    pub data: MemOffset<Buf>,
}

impl<const SIZE: usize, Buf: MemRead> Binder<Buf> for Bytes<SIZE, Buf> {
    fn bind_unchecked(data: MemOffset<Buf>) -> Self {
        Self { data }
    }
}

impl<const SIZE: usize, Buf: MemRead> std::ops::Deref for Bytes<SIZE, Buf> {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        &self.data.as_mem()[..SIZE]
    }
}

pub struct ByteString<const SIZE: usize, Buf> {
    pub data: Buf,
}

impl<const SIZE: usize, Buf> ByteString<SIZE, Buf> {
    pub fn new(data: Buf) -> Self {
        Self { data }
    }
}

impl<const SIZE: usize, Buf: MemRead> ByteString<SIZE, Buf> {
    pub fn as_str(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(self.as_slice())
    }
    pub unsafe fn as_str_unchecked(&self) -> &str {
        unsafe { std::str::from_utf8_unchecked(self.as_slice()) }
    }
    pub fn as_slice(&self) -> &[u8] {
        self.data.mem_get_bytestring(0, SIZE)
    }
}

#[inline(always)]
pub fn byte_str<Buf: MemRead>(data: &MemOffset<Buf>, offset: usize, size: usize) -> Result<&'_ str, StringBindError> {
    std::str::from_utf8(data.mem_get_bytestring(offset, size)).map_err(StringBindError::from)
}

#[derive(Debug)]
pub struct ArrayView<Inner, Buf: MemRead> {
    data: MemOffset<Buf>,
    size: usize,
    entity: usize,
    phantom: std::marker::PhantomData<Inner>,
}

impl<Inner, Buf: MemRead> ArrayView<Inner, Buf> {
    pub fn new(data: MemOffset<Buf>, size: usize, entity: usize) -> Self {
        ArrayView {
            data,
            size,
            entity,
            phantom: std::marker::PhantomData,
        }
    }

    #[inline(always)]
    pub fn iter(self) -> ArrayIter<Inner, Buf> {
        ArrayIter { array: self, index: 0 }
    }
}

impl<Inner: Binder<Buf>, Buf: MemRead + Copy> ArrayView<Inner, Buf> {
    #[inline(always)]
    pub fn get(&self, idx: usize) -> Option<Inner> {
        if idx > self.size {
            return None;
        }
        Some(self.get_unchecked(idx))
    }

    #[inline(always)]
    pub fn get_unchecked(&self, idx: usize) -> Inner {
        Inner::bind_unchecked(self.data.view(idx * self.entity))
    }
}

pub struct ArrayIter<Inner, Buf: MemRead> {
    array: ArrayView<Inner, Buf>,
    index: usize,
}

impl<Inner: Binder<Buf>, Buf: MemRead + Copy> IntoIterator for ArrayView<Inner, Buf> {
    type Item = Inner;
    type IntoIter = ArrayIter<Inner, Buf>;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        ArrayIter { array: self, index: 0 }
    }
}

impl<Inner: Binder<Buf>, Buf: MemRead + Copy> std::iter::Iterator for ArrayIter<Inner, Buf> {
    type Item = Inner;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index < self.array.size {
            let idx = self.index;
            self.index += 1;
            Some(self.array.get_unchecked(idx))
        } else {
            None
        }
    }
}

pub struct Array<Counter, Inner, const SIZE: usize, Buf: MemRead> {
    buf: MemOffset<Buf>,
    phantom: std::marker::PhantomData<(Counter, Inner)>,
}

impl<Counter, Inner, const SIZE: usize, Buf: MemRead> Binder<Buf> for Array<Counter, Inner, SIZE, Buf> {
    #[inline(always)]
    fn bind_unchecked(data: MemOffset<Buf>) -> Self {
        Self {
            buf: data,
            phantom: std::marker::PhantomData,
        }
    }
}

impl<Counter, Inner, const SIZE: usize, Buf: MemRead> Array<Counter, Inner, SIZE, Buf> {
    pub fn new(data: Buf) -> Self {
        Self::bind_unchecked(data.into())
    }
}

impl<Counter, Inner, const SIZE: usize, Buf> Array<Counter, Inner, SIZE, Buf>
where
    Buf: MemRead + Copy,
    Counter: TryInto<usize> + Copy,
{
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.buf.mem_get_primitive::<Counter>(0).try_into().unwrap_or(0)
    }
    #[deprecated = "Use len function"]
    pub fn size(&self) -> usize { self.len() }

    pub fn data(&self) -> ArrayView<Inner, Buf> {
        ArrayView::<Inner, Buf>::new(
            self.buf.view(std::mem::size_of::<Counter>()),
            self.len(),
            std::mem::size_of::<Inner>(),
        )
    }

    pub fn iter(&self) -> ArrayIter<Inner, Buf> {
        ArrayIter {
            array: self.data(),
            index: 0,
        }
    }
}

impl<Counter, Inner, const SIZE: usize, Buf> IntoIterator for Array<Counter, Inner, SIZE, Buf>
where
    Inner: Binder<Buf>,
    Buf: MemRead + Copy,
    Counter: TryInto<usize> + Copy,
{
    type Item = Inner;
    type IntoIter = ArrayIter<Inner, Buf>;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<Counter, Inner, const SIZE: usize, Buf> Array<Counter, Inner, SIZE, Buf>
where
    Buf: MemRead + Copy,
    Inner: Binder<Buf>,
    Counter: Copy,
{
    pub fn index(&self, index: usize) -> Inner {
        Inner::bind_unchecked(self.buf.view(std::mem::size_of::<Counter>() + std::mem::size_of::<Inner>() * index))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct GenericOffsetPtr {
    pub offset: u32,
    pub size: u32,
    pub entity: u32,
}

pub trait OffsetPtrImpl {
    const SIZE: usize;
    fn offset<Buf: MemRead>(buf: &Buf) -> usize;
    fn size<Buf: MemRead>(buf: &Buf) -> usize;
    fn entity<Buf: MemRead>(buf: &Buf) -> usize;

    fn write<Buf: MemGrow>(buf: &mut Buf, ptr: GenericOffsetPtr);
    fn resize<Buf: MemGrow>(buf: &mut Buf, mut ptr: GenericOffsetPtr) {
        ptr.offset = buf.mem_size() as u32;
        buf.mem_resize(ptr.entity as usize * ptr.size as usize);
        Self::write(buf, ptr)
    }
}

pub struct OffsetPtrDefault {}

impl OffsetPtrDefault {
    fn offset_field<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u32>(0) as usize
    }

    fn entity_field<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u8>(7) as usize
    }
}

impl OffsetPtrImpl for OffsetPtrDefault {
    const SIZE: usize = 8;

    fn offset<Buf: MemRead>(buf: &Buf) -> usize {
        let offset = Self::offset_field(buf);
        if Self::entity_field(buf) == 255 {
            offset + 4
        } else {
            offset
        }
    }

    fn size<Buf: MemRead>(buf: &Buf) -> usize {
        let ptr = &buf.as_mem()[4..];
        (ptr[0] as usize) | ((ptr[1] as usize) << 8) | ((ptr[2] as usize) << 16)
    }

    fn entity<Buf: MemRead>(buf: &Buf) -> usize {
        let v = Self::entity_field(buf);
        if v == 255 {
            buf.mem_get_primitive::<u32>(Self::offset_field(buf)) as usize
        } else {
            v
        }
    }

    fn write<Buf: MemGrow>(buf: &mut Buf, ptr: GenericOffsetPtr) {
        buf.mem_set_primitive::<u32>(0, ptr.offset as u32);
        buf.mem_set_primitive::<u16>(4, (ptr.size & 0xffffu32) as u16);
        buf.mem_set_primitive::<u8>(4, (ptr.size >> 16) as u8);
        buf.mem_set_primitive::<u16>(7, ptr.entity as u16);
    }

    fn resize<Buf: MemGrow>(buf: &mut Buf, mut ptr: GenericOffsetPtr) {
        ptr.offset = buf.mem_size() as u32;

        let extra = if ptr.entity > 254 { 4 } else { 0 };
        buf.mem_resize(extra + ptr.entity as usize * ptr.size as usize);
        if ptr.entity > 254 {
            buf.mem_set_primitive::<u32>(ptr.offset as usize, ptr.entity);
            ptr.entity = 255;
        }
        Self::write(buf, ptr)
    }
}

pub struct OffsetPtrLegacyShort {}

impl OffsetPtrImpl for OffsetPtrLegacyShort {
    const SIZE: usize = 4;

    fn offset<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u16>(0) as usize
    }

    fn size<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u16>(2) as usize
    }

    fn entity<Buf: MemRead>(_buf: &Buf) -> usize {
        0
    }

    fn write<Buf: MemGrow>(buf: &mut Buf, ptr: GenericOffsetPtr) {
        buf.mem_set_primitive::<u16>(0, ptr.offset as u16);
        buf.mem_set_primitive::<u16>(2, ptr.size as u16);
    }
}

pub struct OffsetPtrLegacyLong {}

impl OffsetPtrImpl for OffsetPtrLegacyLong {
    const SIZE: usize = 8;

    fn offset<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u32>(0) as usize
    }

    fn size<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u16>(4) as usize
    }

    fn entity<Buf: MemRead>(buf: &Buf) -> usize {
        buf.mem_get_primitive::<u16>(6) as usize
    }

    fn write<Buf: MemGrow>(buf: &mut Buf, ptr: GenericOffsetPtr) {
        buf.mem_set_primitive::<u32>(0, ptr.offset as u32);
        buf.mem_set_primitive::<u16>(4, ptr.size as u16);
        buf.mem_set_primitive::<u16>(6, ptr.entity as u16);
    }
}

pub struct OffsetPtr<Inner, Ptr: OffsetPtrImpl, Buf: MemRead> {
    buf: MemOffset<Buf>,
    phantom: std::marker::PhantomData<(Inner, Ptr)>,
}

impl<Inner, Ptr: OffsetPtrImpl, Buf: MemRead> Binder<Buf> for OffsetPtr<Inner, Ptr, Buf> {
    #[inline(always)]
    fn bind_view(data: MemOffset<Buf>) -> Result<Self, BindError> {
        let size = data.mem_size();
        if size < std::mem::size_of::<Ptr>() {
            return Err(BindError::new_size(std::mem::size_of::<Ptr>()));
        }
        let offset = Ptr::offset(&data);
        let full = Ptr::size(&data) * Ptr::entity(&data);
        if full != 0 && offset + full > size {
            Err(BindError::new_size(offset + full))
        } else {
            Ok(Self::bind_unchecked(data))
        }
    }

    #[inline(always)]
    fn bind_unchecked(data: MemOffset<Buf>) -> Self {
        Self{buf: data, phantom: std::marker::PhantomData}
    }
}

impl<Inner, Ptr: OffsetPtrImpl, Buf> OffsetPtr<Inner, Ptr, Buf>
where
    Buf: MemRead,
{
    #[inline(always)]
    pub fn new(data: MemOffset<Buf>) -> Result<Self, BindError> {
        Self::bind_view(data)
    }

    #[inline(always)]
    pub fn new_unchecked(data: MemOffset<Buf>) -> Self {
        Self::bind_unchecked(data)
    }

    #[deprecated = "Use len function"]
    pub fn size(&self) -> usize { self.len() }

    #[inline(always)]
    pub fn len(&self) -> usize {
        <Ptr as OffsetPtrImpl>::size(&self.buf) as usize
    }

    pub fn offset(&self) -> usize {
        <Ptr as OffsetPtrImpl>::offset(&self.buf) as usize
    }

    pub fn entity(&self) -> usize {
        <Ptr as OffsetPtrImpl>::entity(&self.buf) as usize
    }
}

impl<Inner, Ptr: OffsetPtrImpl, Buf> OffsetPtr<Inner, Ptr, Buf>
where
    Buf: MemRead + Copy,
{
    pub fn data(&self) -> MemOffset<Buf> {
        self.buf.view(self.offset())
    }

    pub fn array(&self) -> ArrayView<Inner, Buf> {
        ArrayView::new(self.buf.view(self.offset()), self.len(), self.entity())
    }

    pub fn iter(&self) -> ArrayIter<Inner, Buf> {
        ArrayIter {
            array: self.array(),
            index: 0,
        }
    }
}

impl<Inner: Binder<Buf>, Ptr: OffsetPtrImpl, Buf: MemGrow> OffsetPtr<Inner, Ptr, Buf> {
    pub fn resize(&mut self, size: usize) {
        Ptr::resize(
            &mut self.buf,
            GenericOffsetPtr {
                offset: 0,
                size: size as u32,
                entity: 0,
            },
        )
    }
}

impl<Inner: Binder<Buf>, Ptr: OffsetPtrImpl, Buf: MemRead + Copy> OffsetPtr<Inner, Ptr, Buf> {
    pub fn get(&self, idx: usize) -> Inner {
        let entity = self.entity();
        let offset = self.offset();
        Inner::bind_unchecked(self.buf.view(offset + idx * entity))
    }
}

impl<Inner: Binder<Buf>, Ptr: OffsetPtrImpl, Buf: MemRead + Copy> IntoIterator for OffsetPtr<Inner, Ptr, Buf> {
    type Item = Inner;
    type IntoIter = ArrayIter<Inner, Buf>;

    #[inline(always)]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub struct OffsetString<Ptr: OffsetPtrImpl, Buf: MemRead>(OffsetPtr<u8, Ptr, Buf>);

impl<Ptr: OffsetPtrImpl, Buf: MemRead> Binder<Buf> for OffsetString<Ptr, Buf> {
    #[inline(always)]
    fn bind_view(data: MemOffset<Buf>) -> Result<Self, BindError> {
        OffsetPtr::<u8, Ptr, Buf>::bind_view(data).map(|x| Self(x))
    }

    #[inline(always)]
    fn bind_unchecked(data: MemOffset<Buf>) -> Self {
        Self(OffsetPtr::<u8, Ptr, Buf>::bind_unchecked(data))
    }
}

impl<Ptr: OffsetPtrImpl, Buf> OffsetString<Ptr, Buf>
where
    Buf: MemRead,
{
    #[inline(always)]
    pub fn new(data: MemOffset<Buf>) -> Result<Self, BindError> {
        OffsetPtr::<u8, Ptr, Buf>::new(data).map(|x| Self(x))
    }

    #[inline(always)]
    pub fn new_unchecked(data: MemOffset<Buf>) -> Self {
        Self(OffsetPtr::<u8, Ptr, Buf>::new_unchecked(data))
    }

    #[deprecated = "Use len function"]
    pub fn size(&self) -> usize { self.len() }

    #[inline(always)]
    pub fn len(&self) -> usize {
        std::cmp::max(self.0.len(), 1) - 1
    }

    #[inline(always)]
    pub fn data(&self) -> Result<&'_ str, std::str::Utf8Error> {
        let size = self.len();
        let offset = self.0.offset();
        if size == 0 {
            Ok("")
        } else {
            std::str::from_utf8(&self.0.buf.as_mem()[offset..offset + size])
        }
    }
}

#[inline(always)]
pub fn offset_str<Ptr: OffsetPtrImpl, Buf: MemRead>(
    data: &MemOffset<Buf>,
    mut offset: usize,
) -> Result<&'_ str, StringBindError> {
    let this = OffsetString::<Ptr, &[u8]>::new(MemOffset::new(data.as_mem()).view(offset))?;
    let size = this.len();
    offset += this.0.offset();
    if size == 0 {
        Ok("")
    } else {
        std::str::from_utf8(&data.as_mem()[offset..offset + size]).map_err(StringBindError::from)
    }
}

pub struct PMap<Buf: MemRead>(Buf);

impl<Buf: MemRead> PMap<Buf> {
    #[inline(always)]
    pub fn new(buf: Buf) -> Self {
        Self(buf)
    }

    #[inline(always)]
    pub fn get(&self, index: i32) -> bool {
        if index < 0 {
            return true;
        }
        self.0.mem_get_primitive::<u8>(index as usize / 8) & (1 << (index & 0xf)) != 0
    }
}
