//! Tells when macOS has saved a picture of the screen. macOS calls us when something in
//! that folder changes, so nothing is looked at in between. Spotlight would know the files
//! in every folder, but it can take minutes to see a new one.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null_mut};
use std::time::Duration;

use boncuk_core::Result;
use boncuk_core::clips::Copied;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::AllocAnyThread;
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_graphics::CGImage;
use objc2_core_services::*;
use objc2_foundation::{NSString, NSUserDefaults};

use crate::picture;

/// macOS marks its own pictures of the screen with this.
const MARK: &CStr = c"com.apple.metadata:kMDItemIsScreenCapture";
/// An older one that is moved or renamed is not news.
const FRESH: Duration = Duration::from_secs(60);

struct Ear {
    folder: PathBuf,
    /// A file can change several times while it is written.
    told: RefCell<Vec<u64>>,
    tell: Box<dyn Fn(&Path)>,
}

pub struct Screenshots {
    folder: PathBuf,
    stream: FSEventStreamRef,
    queue: DispatchRetained<DispatchQueue>,
    ear: *mut Ear,
}

/// Where the person lets macOS keep them. It is the desktop until somebody changes it.
pub fn folder() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let chosen = NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&NSString::from_str("com.apple.screencapture")))
        .and_then(|settings| settings.stringForKey(&NSString::from_str("location")))
        .map(|path| path.to_string())
        .map(|path| path.strip_prefix("~/").map_or_else(|| PathBuf::from(&path), |rest| home.join(rest)));
    chosen.filter(|path| path.is_dir()).or_else(|| Some(home.join("Desktop")))
}

impl Screenshots {
    /// Only those from now on. `tell` runs on a thread of its own, one after the other.
    pub fn new(folder: PathBuf, tell: impl Fn(&Path) + Send + 'static) -> Option<Self> {
        // The notices name the real place.
        let real = folder.canonicalize().ok()?;
        let paths = CFArray::from_retained_objects(&[CFString::from_str(&real.to_string_lossy())]);
        let queue = DispatchQueue::new("boncuk.screenshots", None);
        let ear = Box::into_raw(Box::new(Ear { folder: real, told: RefCell::default(), tell: Box::new(tell) }));
        let mut context =
            FSEventStreamContext { version: 0, info: ear.cast(), retain: None, release: None, copyDescription: None };
        // SAFETY: `ear` lives until the queue has run its last notice, see `drop`.
        unsafe {
            let stream = FSEventStreamCreate(
                None,
                Some(heard),
                &mut context,
                paths.as_opaque(),
                kFSEventStreamEventIdSinceNow,
                0.3,
                kFSEventStreamCreateFlagFileEvents,
            );
            if stream.is_null() {
                drop(Box::from_raw(ear));
                return None;
            }
            let made = Self { folder, stream, queue, ear };
            FSEventStreamSetDispatchQueue(stream, Some(&made.queue));
            FSEventStreamStart(stream).then_some(made)
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Screenshots {
    fn drop(&mut self) {
        // SAFETY: made in `new`. No notice comes after this, but one may still be running,
        // and the queue does one thing at a time.
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
        }
        let ear = self.ear as usize;
        self.queue.exec_async(move || drop(unsafe { Box::from_raw(ear as *mut Ear) }));
    }
}

unsafe extern "C-unwind" fn heard(
    _: ConstFSEventStreamRef,
    ear: *mut c_void,
    count: usize,
    paths: NonNull<c_void>,
    _: NonNull<FSEventStreamEventFlags>,
    _: NonNull<FSEventStreamEventId>,
) {
    // SAFETY: documented as so many C strings, and `ear` is ours.
    let (ear, paths) =
        unsafe { (&*ear.cast::<Ear>(), std::slice::from_raw_parts(paths.cast::<*const c_char>().as_ptr(), count)) };
    for path in paths {
        let path = PathBuf::from(unsafe { CStr::from_ptr(*path) }.to_string_lossy().into_owned());
        if path.parent() == Some(&ear.folder)
            && let Some(file) = fresh(&path)
            && !ear.told.borrow().contains(&file)
            && is_marked(&path)
        {
            let mut told = ear.told.borrow_mut();
            told.insert(0, file);
            told.truncate(16);
            drop(told);
            (ear.tell)(&path);
        }
    }
}

/// The number of the file, when it is a picture that was made just now.
fn fresh(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_string_lossy();
    let kind = path.extension()?.to_string_lossy().to_lowercase();
    if name.starts_with('.') || !["png", "jpg", "jpeg", "heic", "tiff", "gif"].contains(&kind.as_str()) {
        return None;
    }
    let about = path.metadata().ok()?;
    // A clock that was set back must not hide it.
    let new = about.created().ok()?.elapsed().map_or(true, |age| age < FRESH);
    (new && about.is_file()).then(|| about.ino())
}

fn is_marked(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: asks only how long the mark is.
    unsafe { libc::getxattr(path.as_ptr(), MARK.as_ptr(), null_mut(), 0, 0, 0) >= 0 }
}

/// The file as something that was copied. macOS may first ask whether we may look into its
/// folder, and this waits for the answer: never call it on the main thread.
pub fn read(path: &Path) -> Result<Copied> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = picture::decode(&data)?;
    let (width, height) = (CGImage::width(Some(&image)) as u32, CGImage::height(Some(&image)) as u32);
    let png = if data.starts_with(b"\x89PNG") { data } else { picture::encode(&image, "public.png", 1.0)? };
    Ok(Copied::Picture { png, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_picture_of_the_screen_is_told() {
        let folder = std::env::temp_dir().join(format!("boncuk-shots-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inside")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let ears = Screenshots::new(folder.clone(), move |path| tx.send(path.to_owned()).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/icons/icon.png");
        let save = |name: &str, marked: bool| {
            let path = folder.join(name);
            std::fs::write(&path, std::fs::read(&icon).unwrap()).unwrap();
            let at = CString::new(path.as_os_str().as_bytes()).unwrap();
            if marked {
                assert_eq!(unsafe { libc::setxattr(at.as_ptr(), MARK.as_ptr(), c"yes".as_ptr().cast(), 3, 0, 0) }, 0);
            }
            path
        };
        save("plain.png", false);
        save("film.mov", true);
        save("inside/deep.png", true);
        let shot = save("Ekran Resmi ş.png", true);
        let told = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(told.file_name().unwrap().len(), shot.file_name().unwrap().len());
        assert!(matches!(read(&told), Ok(Copied::Picture { width, .. }) if width > 0));
        // Once, also after a new name.
        std::fs::rename(&shot, folder.join("other.png")).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
        drop(ears);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
