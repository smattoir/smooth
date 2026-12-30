//! A window of our own right below one of another program: a thick line that looks out around it, and glass for one that lets
//! something through. Clicks go through it. The compositor of Windows draws it, so moving it costs next to nothing.
use super::dress::Want;
use smooth_compose::effect::Effect;
use smooth_core::color::Color;
use smooth_core::extras::Outline;
use smooth_platform::util::see_behind;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const CLASS: PCWSTR = w!("SmoothUnder");

fn colour(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub struct Unders {
    c: Compositor,
    _queue: DispatcherQueueController,
}
impl Unders {
    /// For the thread this is called on. It has to take its messages.
    pub fn new() -> Result<Unders> {
        unsafe extern "system" fn quiet(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED)?;
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let o = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
            let queue = CreateDispatcherQueueController(o)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: CLASS, ..Default::default() });
            Ok(Unders { c: Compositor::new()?, _queue: queue })
        }
    }
    pub fn make(&self) -> Result<Under> {
        unsafe {
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let h = Own(CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None)?);
            if !see_behind(smooth_platform::util::id(h.0)) {
                let _ = SetLayeredWindowAttributes(h.0, COLORREF(0), 255, LWA_ALPHA);
            }
            let on = BOOL(1);
            for what in [DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_EXCLUDED_FROM_PEEK, DWMWA_TRANSITIONS_FORCEDISABLED] {
                let _ = DwmSetWindowAttribute(h.0, what, &on as *const _ as _, 4);
            }
            let c = &self.c;
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h.0, false)?;
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            target.SetRoot(&root)?;

            let (pane, hole) = (c.CreateContainerVisual()?, c.CreateRoundedRectangleGeometry()?);
            pane.SetClip(&c.CreateGeometricClipWithGeometry(&hole)?)?;
            let (blur, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
            for v in [&blur, &tint] {
                v.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                pane.Children()?.InsertAtTop(v)?;
            }
            if let Ok(behind) = c.CreateHostBackdropBrush() {
                let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                let brush = c.CreateEffectFactory(&Effect::saturation(src.cast::<IGraphicsEffectSource>()?, 1.55))?.CreateBrush()?;
                brush.SetSourceParameter(h!("behind"), &behind)?;
                blur.SetBrush(&brush)?;
            }
            let (line, ring) = (c.CreateShapeVisual()?, c.CreateRoundedRectangleGeometry()?);
            line.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            let stroke = c.CreateSpriteShapeWithGeometry(&ring)?;
            line.Shapes()?.Append(&stroke)?;
            root.Children()?.InsertAtTop(&pane)?;
            root.Children()?.InsertAtTop(&line)?;
            Ok(Under { c: c.clone(), _target: target, pane, hole, blur, tint, line, ring, stroke, inked: None, vivid: 155, at: RECT::default(), shown: false, h })
        }
    }
}

struct Own(HWND);
impl Drop for Own {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}
pub struct Under {
    c: Compositor,
    _target: DesktopWindowTarget,
    pane: ContainerVisual,
    hole: CompositionRoundedRectangleGeometry,
    blur: SpriteVisual,
    tint: SpriteVisual,
    line: ShapeVisual,
    ring: CompositionRoundedRectangleGeometry,
    stroke: CompositionSpriteShape,
    /// The colours and style that are in the brushes.
    inked: Option<(Color, Color, (Color, Color), bool)>,
    /// Saturation per cent currently in `blur`.
    vivid: u32,
    at: RECT,
    shown: bool,
    // The last one to go.
    h: Own,
}
impl Under {
    /// Whether nothing that can be seen is between that window and this one.
    pub fn is_below(&self, over: HWND) -> bool {
        let mut at = over;
        // The order can change meanwhile, so not forever.
        for _ in 0..200 {
            match unsafe { GetWindow(at, GW_HWNDNEXT) } {
                Ok(h) if h == self.h.0 => return true,
                Ok(h) if !super::seen(h) => at = h,
                _ => return false,
            }
        }
        false
    }
    /// Below that window, which is at `r`.
    pub fn put(&mut self, over: HWND, r: RECT, w: &Want, line: bool, glass: bool, max: bool) -> Result<()> {
        unsafe {
            let scale = GetDpiForWindow(over).max(96) as f32 / 96.0;
            let glass_rim = w.outline == Outline::Glass;
            let ink = (w.line.0, w.line.1, w.tint, glass_rim);
            if self.inked != Some(ink) {
                self.ink(ink)?;
            }
            let vivid = (w.vivid * 100.0).round() as u32;
            if self.vivid != vivid {
                if let Ok(behind) = self.c.CreateHostBackdropBrush() {
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let brush = self.c.CreateEffectFactory(&Effect::saturation(src.cast::<IGraphicsEffectSource>()?, w.vivid))?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.blur.SetBrush(&brush)?;
                }
                self.vivid = vivid;
            }
            let t = (w.line_width * scale).round().max(1.0);
            let (wide, high) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
            // A maximised window has straight corners.
            let round = if max { 0.0 } else { w.radius(scale) };
            // Never further out than the window, or it would be seen next to it.
            self.pane.SetIsVisible(glass)?;
            self.pane.SetOffset(Vector3 { X: t, Y: t, Z: 0.0 })?;
            self.pane.SetSize(v2(wide, high))?;
            self.hole.SetOffset(v2(1.0, 1.0))?;
            self.hole.SetSize(v2(wide - 2.0, high - 2.0))?;
            self.hole.SetCornerRadius(v2(round, round))?;
            // A pixel of it goes under the window, so that nothing shines through between the two.
            let thick = t + 1.0;
            self.line.SetIsVisible(line)?;
            self.stroke.SetStrokeThickness(thick)?;
            self.ring.SetOffset(v2(thick / 2.0, thick / 2.0))?;
            self.ring.SetSize(v2(wide + t * 2.0 - thick, high + t * 2.0 - thick))?;
            let outer = if round > 0.0 { round + t - thick / 2.0 } else { 0.0 };
            self.ring.SetCornerRadius(v2(outer, outer))?;
            let t = t as i32;
            // Each time, as another window may have come between the two.
            let mut how = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW;
            if self.at == r {
                how |= SWP_NOMOVE | SWP_NOSIZE;
            }
            if !std::mem::replace(&mut self.shown, true) {
                how |= SWP_SHOWWINDOW;
            }
            self.at = r;
            SetWindowPos(self.h.0, Some(over), r.left - t, r.top - t, r.right - r.left + t * 2, r.bottom - r.top + t * 2, how)
        }
    }
    fn ink(&mut self, ink: (Color, Color, (Color, Color), bool)) -> Result<()> {
        let b = self.c.CreateLinearGradientBrush()?;
        b.SetStartPoint(v2(0.0, 0.0))?;
        b.SetEndPoint(v2(1.0, 1.0))?;
        if ink.3 {
            // Luminous liquid-glass catchlight across the corners.
            let stops = [(0.0, ink.0), (0.5, ink.1), (1.0, ink.0.alpha(ink.0.a * 0.72))];
            for (at, col) in stops {
                b.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(at, colour(col))?)?;
            }
        } else {
            for (at, col) in [(0.0, ink.0), (1.0, ink.1)] {
                b.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(at, colour(col))?)?;
            }
        }
        self.stroke.SetStrokeBrush(&b)?;
        let veil = self.c.CreateLinearGradientBrush()?;
        veil.SetStartPoint(v2(0.0, 0.0))?;
        veil.SetEndPoint(v2(0.0, 1.0))?;
        for (at, col) in [(0.0, ink.2 .0), (1.0, ink.2 .1)] {
            veil.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(at, colour(col))?)?;
        }
        self.tint.SetBrush(&veil)?;
        self.inked = Some(ink);
        Ok(())
    }
}
