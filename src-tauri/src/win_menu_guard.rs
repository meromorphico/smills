
#[cfg(windows)]
pub mod menu_guard {
    use std::sync::Mutex;

    const GWLP_WNDPROC: i32 = -4;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU: isize = 0xF100;

    static PROCS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

    type WndProc = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

    unsafe extern "system" fn smills_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_SYSCOMMAND && (wparam as isize & 0xFFF0) == SC_KEYMENU {

            return 0;
        }
        let original = {
            let guard = PROCS.lock().unwrap_or_else(|e| e.into_inner());
            guard.iter().find(|(h, _)| *h == hwnd).map(|(_, p)| *p).unwrap_or(0)
        };
        if original == 0 {
            return 0;
        }
        CallWindowProcW(std::mem::transmute::<isize, WndProc>(original), hwnd, msg, wparam, lparam)
    }

    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn CallWindowProcW(
            prev: WndProc,
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
    }

    pub unsafe fn install(hwnd: isize) {
        let original = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if original == 0 {
            return;
        }
        {
            let mut guard = PROCS.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.iter().any(|(h, _)| *h == hwnd) {
                guard.push((hwnd, original));
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, smills_proc as *const () as isize);
    }
}
