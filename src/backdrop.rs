//! Optional native DWM backdrop; no external runtime or background worker.
#[cfg(windows)]
pub(crate) fn apply(frame:&eframe::Frame,enabled:bool,dark:bool)->bool{
    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
    use std::ffi::c_void;
    #[link(name="dwmapi")]
    extern "system"{
        fn DwmSetWindowAttribute(hwnd:*mut c_void,attribute:u32,value:*const c_void,size:u32)->i32;
        fn DwmExtendFrameIntoClientArea(hwnd:*mut c_void,margins:*const Margins)->i32;
    }
    #[repr(C)]struct Margins{left:i32,right:i32,top:i32,bottom:i32}
    let Ok(handle)=frame.window_handle() else{return false;};
    let RawWindowHandle::Win32(win)=handle.as_raw() else{return false;};
    let hwnd=win.hwnd.get() as *mut c_void;
    let mode:i32=if enabled{4}else{1}; // DWMSBT_TABBEDWINDOW / NONE
    let dark:i32=i32::from(dark);
    let margins=Margins{left:if enabled{-1}else{0},right:0,top:0,bottom:0};
    // SAFETY: HWND is borrowed from the live frame; values are initialized and valid during each synchronous call.
    unsafe{
        let _=DwmSetWindowAttribute(hwnd,20,(&dark as *const i32).cast(),4);
        let result=DwmSetWindowAttribute(hwnd,38,(&mode as *const i32).cast(),4);
        if result<0{return false;}
        if DwmExtendFrameIntoClientArea(hwnd,&margins)<0{
            let none=1i32;let _=DwmSetWindowAttribute(hwnd,38,(&none as *const i32).cast(),4);return false;
        }
    }
    enabled
}
#[cfg(not(windows))]
pub(crate) fn apply(_: &eframe::Frame,_:bool,_:bool)->bool{false}
