//! The graphics card, as macOS tells it.
use super::iokit::all;
pub use crate::unix::health::{allow, stop, Frames, Meter};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSDictionary, NSNumber, NSString};

#[derive(Default)]
pub struct Gpu;
impl Gpu {
    /// How busy it is. How warm, it does not say.
    pub fn look(&mut self) -> (Option<i32>, Option<i32>) {
        (autoreleasepool(|_| all(c"IOAccelerator").iter().filter_map(|t| {
            let all = t.get("PerformanceStatistics")?;
            let one = all.downcast_ref::<NSDictionary>()?.objectForKey(&NSString::from_str("Device Utilization %"))?;
            Some(one.downcast_ref::<NSNumber>()?.as_i64().clamp(0, 100) as i32)
        }).max()), None)
    }
}
