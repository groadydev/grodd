//! What macOS knows about the things in and on this computer.
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSNumber, NSString};
use std::ffi::{c_char, c_void, CStr};

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(port: u32, what: *mut c_void, all: *mut u32) -> i32;
    fn IOIteratorNext(all: u32) -> u32;
    fn IOObjectRelease(one: u32) -> i32;
    fn IORegistryEntrySearchCFProperty(one: u32, plane: *const c_char, key: *const NSString, how: *const c_void, options: u32) -> *mut AnyObject;
}

pub struct Thing(u32);
impl Drop for Thing {
    fn drop(&mut self) { unsafe { IOObjectRelease(self.0); } }
}

/// Everything of this kind.
pub fn all(kind: &CStr) -> Vec<Thing> {
    let mut list = 0;
    unsafe {
        if IOServiceGetMatchingServices(0, IOServiceMatching(kind.as_ptr()), &mut list) != 0 { return Vec::new() }
        let out = std::iter::from_fn(|| Some(IOIteratorNext(list)).filter(|t| *t != 0).map(Thing)).collect();
        if list != 0 { IOObjectRelease(list); }
        out
    }
}

impl Thing {
    /// What is known about it, or about what it is a part of.
    pub fn get(&self, key: &str) -> Option<Retained<AnyObject>> {
        // 1 goes on to the next one, and 2 upwards.
        unsafe { Retained::from_raw(IORegistryEntrySearchCFProperty(self.0, c"IOService".as_ptr(), &*NSString::from_str(key), std::ptr::null(), 3)) }
    }
    pub fn text(&self, key: &str) -> Option<String> { Some(self.get(key)?.downcast_ref::<NSString>()?.to_string()) }
    pub fn number(&self, key: &str) -> Option<i64> { Some(self.get(key)?.downcast_ref::<NSNumber>()?.as_i64()) }
}
