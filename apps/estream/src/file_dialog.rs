//! File and folder pickers owned by Clutch's active window, so they open in front of it
//! (an ownerless picker can open behind the studio window).

/// A picker owned by the window that has focus, when there is one.
pub fn new() -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    #[cfg(windows)]
    if let Some(owner) = owner::Owner::active() {
        return dialog.set_parent(&owner);
    }
    dialog
}

#[cfg(windows)]
mod owner {
    use slint::winit_030::winit::raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
        Win32WindowHandle, WindowHandle,
    };
    use std::num::NonZeroIsize;

    pub struct Owner(RawWindowHandle);

    impl Owner {
        /// This thread's active window (the studio window, when the picker opens from it).
        pub fn active() -> Option<Self> {
            // SAFETY: GetActiveWindow only reads this thread's input state.
            let hwnd = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
            let hwnd = NonZeroIsize::new(hwnd.0 as isize)?;
            Some(Self(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd))))
        }
    }

    impl HasWindowHandle for Owner {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: the handle is a live window of this thread for the picker's lifetime;
            // the picker runs modally on this thread before the window can close.
            Ok(unsafe { WindowHandle::borrow_raw(self.0) })
        }
    }

    impl HasDisplayHandle for Owner {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Ok(DisplayHandle::windows())
        }
    }
}
