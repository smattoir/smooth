//! Native Windows share sheet. Only the user's chosen target receives the batch.
use smooth_core::i18n::tr;
use smooth_platform::util;
use std::cell::RefCell;
use std::sync::Mutex;
use windows::core::*;
use windows::ApplicationModel::DataTransfer::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows_collections::IIterable;

struct Subscription(DataTransferManager, i64);
impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.0.RemoveDataRequested(self.1);
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Subscription>> = const { RefCell::new(None) };
}

fn fill(data: &DataPackage, paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Err(E_INVALIDARG.into());
    }
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        items.push(Some(file.cast::<IStorageItem>()?));
    }
    let items: IIterable<IStorageItem> = items.into();
    data.Properties()?.SetTitle(&HSTRING::from(format!("Smart Drop ({})", paths.len())))?;
    data.SetStorageItemsReadOnly(&items)
}

pub fn show(owner: isize, files: Vec<String>) -> Result<()> {
    ACTIVE.set(None);
    let api = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let hwnd = util::hwnd(owner);
    let manager: DataTransferManager = unsafe { api.GetForWindow(hwnd)? };
    // A window can outlive many menus. Never serve a previous selection twice.
    let pending = Mutex::new(Some(files));
    let token = manager.DataRequested(&TypedEventHandler::new(move |_, args: Ref<DataRequestedEventArgs>| {
        let request = args.ok()?.Request()?;
        let Some(paths) = pending.lock().unwrap().take() else {
            return request.FailWithDisplayText(&HSTRING::from(tr("Not available")));
        };
        let defer = request.GetDeferral()?;
        let worker = request.clone();
        let done = defer.clone();
        let started = std::thread::Builder::new().name("Smart Drop".into()).spawn(move || {
            use windows::Win32::System::WinRT::*;
            let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            if init.is_err() || worker.Data().and_then(|d| fill(&d, &paths)).is_err() {
                let _ = worker.FailWithDisplayText(&HSTRING::from(tr("Not available")));
            }
            let _ = done.Complete();
            drop((worker, done));
            if init.is_ok() {
                unsafe { RoUninitialize() };
            }
        });
        if started.is_err() {
            let _ = request.FailWithDisplayText(&HSTRING::from(tr("Not available")));
            defer.Complete()?;
        }
        Ok(())
    }))?;
    let subscription = Subscription(manager, token);
    unsafe { api.ShowShareUIForWindow(hwnd)? };
    ACTIVE.set(Some(subscription));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;

    #[test]
    fn native_share_package_is_complete_or_empty() -> Result<()> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let dir = std::env::temp_dir().join(format!("smooth-share-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let paths = ["one.txt", "two.png"].map(|name| dir.join(name).to_str().unwrap().to_owned());
        for path in &paths {
            std::fs::write(path, b"original").unwrap();
        }
        let result = (|| -> Result<()> {
            let _api = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
            for count in [1, 2] {
                let package = DataPackage::new()?;
                fill(&package, &paths[..count])?;
                let list = package.GetView()?.GetStorageItemsAsync()?.join()?;
                assert_eq!(list.Size()? as usize, count);
                for (i, path) in paths[..count].iter().enumerate() {
                    // WinRT expands 8.3 aliases that can appear in the runner's TEMP path.
                    let shared = list.GetAt(i as u32)?.Path()?.to_string();
                    assert_eq!(std::fs::canonicalize(shared).unwrap(), std::fs::canonicalize(path).unwrap());
                }
            }
            let package = DataPackage::new()?;
            assert!(fill(&package, &[]).is_err());
            assert!(fill(&package, &[paths[0].clone(), format!("{}.missing", paths[1])]).is_err());
            assert!(!package.GetView()?.Contains(&StandardDataFormats::StorageItems()?)?);
            Ok(())
        })();
        for path in &paths {
            assert_eq!(std::fs::read(path).unwrap(), b"original");
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
        unsafe { RoUninitialize() };
        result
    }
}
