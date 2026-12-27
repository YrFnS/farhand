//! Against a stand-in for Windows' side, which hands out what a test tells
//! it to and keeps to the rules in Microsoft's documentation: a picture has
//! to be given back before the next is asked for, and not twice.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

use farhand_platform::Pixels;
use farhand_proto::ScreenId;
use windows::Win32::Foundation::{E_NOTIMPL, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_MODE_ROTATION, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_ROTATE90,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_INVALID_CALL, DXGI_ERROR_MORE_DATA,
    DXGI_ERROR_WAIT_TIMEOUT, DXGI_MAPPED_RECT, DXGI_OUTDUPL_DESC, DXGI_OUTDUPL_FRAME_INFO,
    DXGI_OUTDUPL_MOVE_RECT, DXGI_OUTDUPL_POINTER_POSITION, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, IDXGIFactory1, IDXGIObject_Impl, IDXGIOutputDuplication,
    IDXGIOutputDuplication_Impl, IDXGIResource,
};
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows_core::{GUID, HRESULT, IUnknown, Interface, OutRef, Ref, Result as Windows, implement};

use super::*;

const SIZE: (u32, u32) = (6, 4);
const SOON: Duration = Duration::from_millis(40);
const GREEN: [u8; 4] = [0, 255, 0, 255];

enum Step {
    Drawn([u8; 4]),
    /// Something else, with the colour that the screen has meanwhile.
    Pointer(Option<(i32, i32)>, [u8; 4]),
    /// A green pointer of one pixel.
    Shape,
    Fail(HRESULT),
}

struct State {
    steps: VecDeque<Step>,
    held: bool,
    shape: bool,
    /// Every picture drawn from here on, once the steps are used up.
    always: bool,
}

#[implement(IDXGIOutputDuplication)]
struct Stand {
    screen: ID3D11Texture2D,
    gpu: Gpu,
    rotation: DXGI_MODE_ROTATION,
    state: Mutex<State>,
}

impl Stand {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn paint(&self, colour: [u8; 4]) {
        let pixels = colour.repeat((SIZE.0 * SIZE.1) as usize);
        self.gpu
            .copy(&self.screen, &self.gpu.filled(SIZE, &pixels).unwrap());
    }
}

fn now() -> i64 {
    let mut ticks = 0;
    // SAFETY: the pointer is to a live number.
    unsafe { QueryPerformanceCounter(&raw mut ticks) }.unwrap();
    ticks
}

impl IDXGIOutputDuplication_Impl for Stand_Impl {
    fn GetDesc(&self, about: *mut DXGI_OUTDUPL_DESC) {
        let answer = DXGI_OUTDUPL_DESC {
            Rotation: self.rotation,
            ..DXGI_OUTDUPL_DESC::default()
        };
        // SAFETY: the caller gives a place for the answer.
        unsafe { about.write(answer) };
    }

    fn AcquireNextFrame(
        &self,
        wait: u32,
        about: *mut DXGI_OUTDUPL_FRAME_INFO,
        screen: OutRef<IDXGIResource>,
    ) -> Windows<()> {
        let mut state = self.state();
        if state.held {
            return Err(DXGI_ERROR_INVALID_CALL.into());
        }
        let mut answer = DXGI_OUTDUPL_FRAME_INFO::default();
        let step = state.steps.pop_front();
        match step.or(state.always.then_some(Step::Drawn([1, 2, 3, 0]))) {
            Some(Step::Drawn(colour)) => {
                self.paint(colour);
                answer.LastPresentTime = now();
                answer.AccumulatedFrames = 1;
            }
            Some(Step::Pointer(corner, colour)) => {
                self.paint(colour);
                answer.LastMouseUpdateTime = now();
                let (x, y) = corner.unwrap_or((-9, -9));
                answer.PointerPosition = DXGI_OUTDUPL_POINTER_POSITION {
                    Position: POINT { x, y },
                    Visible: corner.is_some().into(),
                };
            }
            Some(Step::Shape) => {
                answer.PointerShapeBufferSize = 4;
                state.shape = true;
            }
            Some(Step::Fail(code)) => return Err(code.into()),
            None => {
                sleep(Duration::from_millis(wait.into()));
                return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
            }
        }
        state.held = true;
        // SAFETY: the caller gives a place for the answer.
        unsafe { about.write(answer) };
        screen.write(Some(self.screen.cast()?))
    }

    fn GetFramePointerShape(
        &self,
        size: u32,
        bytes: *mut c_void,
        used: *mut u32,
        about: *mut DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    ) -> Windows<()> {
        let mut state = self.state();
        assert!(state.held && std::mem::take(&mut state.shape));
        if size < 4 {
            return Err(DXGI_ERROR_MORE_DATA.into());
        }
        // SAFETY: the caller gives places for the answers, and there is room
        // for the four bytes of one pixel.
        unsafe {
            bytes.cast::<[u8; 4]>().write(GREEN);
            used.write(4);
            about.write(DXGI_OUTDUPL_POINTER_SHAPE_INFO {
                Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 as u32,
                Width: 1,
                Height: 1,
                Pitch: 4,
                HotSpot: POINT::default(),
            });
        }
        Ok(())
    }

    fn ReleaseFrame(&self) -> Windows<()> {
        if std::mem::take(&mut self.state().held) {
            Ok(())
        } else {
            Err(DXGI_ERROR_INVALID_CALL.into())
        }
    }

    fn GetFrameDirtyRects(&self, _: u32, _: *mut RECT, _: *mut u32) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetFrameMoveRects(
        &self,
        _: u32,
        _: *mut DXGI_OUTDUPL_MOVE_RECT,
        _: *mut u32,
    ) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }

    fn MapDesktopSurface(&self) -> Windows<DXGI_MAPPED_RECT> {
        Err(E_NOTIMPL.into())
    }

    fn UnMapDesktopSurface(&self) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IDXGIObject_Impl for Stand_Impl {
    fn SetPrivateData(&self, _: *const GUID, _: u32, _: *const c_void) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }

    fn SetPrivateDataInterface(&self, _: *const GUID, _: Ref<IUnknown>) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetPrivateData(&self, _: *const GUID, _: *mut u32, _: *mut c_void) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetParent(&self, _: *const GUID, _: *mut *mut c_void) -> Windows<()> {
        Err(E_NOTIMPL.into())
    }
}

fn capture(
    rotation: DXGI_MODE_ROTATION,
    max_fps: u16,
    always: bool,
    steps: Vec<Step>,
) -> WindowsCapture {
    // SAFETY: takes nothing, and a number.
    let adapter = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
        factory.EnumAdapters1(0).unwrap()
    };
    let gpu = Gpu::new(&adapter.cast().unwrap()).unwrap();
    let stand = Stand {
        screen: gpu.texture(SIZE).unwrap(),
        gpu: gpu.clone(),
        rotation,
        state: Mutex::new(State {
            steps: steps.into(),
            held: false,
            shape: false,
            always,
        }),
    };
    let options = CaptureOptions {
        // Not there, so that nothing real can be opened in its place.
        screen: ScreenId(99),
        max_fps,
    };
    let duplication = Duplication::new(stand.into(), None);
    WindowsCapture::with(
        Arc::default(),
        &options,
        true,
        gpu,
        duplication,
        Awake::new(),
    )
}

fn still(steps: Vec<Step>) -> WindowsCapture {
    capture(DXGI_MODE_ROTATION_IDENTITY, 1000, false, steps)
}

fn next(capture: &mut WindowsCapture) -> Option<Vec<[u8; 3]>> {
    let frame = capture.next_frame(SOON).unwrap()?;
    assert!(frame.captured.elapsed() < Duration::from_millis(500));
    let Pixels::Cpu(cpu) = &frame.pixels else {
        panic!("not in main memory");
    };
    let (pixels, _) = (*cpu.bytes).as_ref().as_chunks::<4>();
    assert_eq!(pixels.len() as u32, frame.width * frame.height);
    Some(pixels.iter().map(|[b, g, r, _]| [*b, *g, *r]).collect())
}

const A: [u8; 4] = [10, 20, 30, 0];
const B: [u8; 4] = [40, 50, 60, 0];

fn all(colour: [u8; 4]) -> Vec<[u8; 3]> {
    vec![[colour[0], colour[1], colour[2]]; (SIZE.0 * SIZE.1) as usize]
}

fn with_pointer(colour: [u8; 4], (x, y): (u32, u32)) -> Vec<[u8; 3]> {
    let mut pixels = all(colour);
    pixels[(y * SIZE.0 + x) as usize] = [0, 255, 0];
    pixels
}

#[test]
fn pictures_come_as_the_screen_changes() {
    let mut capture = still(vec![
        Step::Drawn(A),
        Step::Shape,
        Step::Pointer(Some((2, 1)), A),
        Step::Drawn(B),
        Step::Pointer(None, B),
    ]);
    assert_eq!(next(&mut capture), Some(all(A)));
    // The shape alone shows nowhere yet.
    assert_eq!(next(&mut capture), Some(with_pointer(A, (2, 1))));
    assert_eq!(next(&mut capture), Some(with_pointer(B, (2, 1))));
    assert_eq!(next(&mut capture), Some(all(B)));
    assert_eq!(next(&mut capture), None);
    assert_eq!(capture.size(), SIZE);
}

#[test]
fn the_pointer_goes_out_of_a_still_picture_and_back() {
    let mut capture = still(vec![
        Step::Drawn(A),
        Step::Shape,
        Step::Pointer(Some((2, 1)), A),
    ]);
    assert_eq!(next(&mut capture), Some(all(A)));
    assert_eq!(next(&mut capture), Some(with_pointer(A, (2, 1))));
    capture.set_pointer(true);
    assert_eq!(next(&mut capture), None);
    capture.set_pointer(false);
    assert_eq!(next(&mut capture), Some(all(A)));
    assert_eq!(next(&mut capture), None);
    capture.set_pointer(true);
    assert_eq!(next(&mut capture), Some(with_pointer(A, (2, 1))));
}

#[test]
fn a_pointer_that_moved_unseen_is_drawn_where_it_is() {
    let mut capture = still(vec![
        Step::Shape,
        Step::Drawn(A),
        Step::Pointer(Some((2, 1)), A),
        Step::Pointer(Some((4, 3)), A),
        Step::Drawn(B),
    ]);
    capture.set_pointer(false);
    assert_eq!(next(&mut capture), Some(all(A)));
    // Its movements alone make no pictures.
    assert_eq!(next(&mut capture), Some(all(B)));
    capture.set_pointer(true);
    assert_eq!(next(&mut capture), Some(with_pointer(B, (4, 3))));
}

#[test]
fn the_first_picture_comes_from_a_screen_that_stands_still() {
    // Only the pointer is reported, as on a desktop nobody touches.
    let mut capture = still(vec![Step::Pointer(None, A)]);
    let start = Instant::now();
    assert_eq!(next(&mut capture), Some(all(A)));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(next(&mut capture), None);
    // A better one goes ahead of it.
    let mut capture = still(vec![Step::Pointer(None, A), Step::Drawn(B)]);
    assert_eq!(next(&mut capture), Some(all(B)));
}

#[test]
fn a_turned_screen_has_its_sides_swapped() {
    let steps = vec![Step::Drawn(A)];
    let mut capture = capture(DXGI_MODE_ROTATION_ROTATE90, 1000, false, steps);
    assert_eq!(next(&mut capture), Some(all(A)));
    assert_eq!(capture.size(), (SIZE.1, SIZE.0));
}

#[test]
fn a_screen_that_was_taken_away_is_lost_only_after_a_while() {
    let mut capture = still(vec![Step::Drawn(A), Step::Fail(DXGI_ERROR_ACCESS_LOST)]);
    assert_eq!(next(&mut capture), Some(all(A)));
    let start = Instant::now();
    let error = loop {
        match capture.next_frame(SOON) {
            Ok(frame) => assert!(frame.is_none()),
            Err(error) => break error,
        }
        assert!(start.elapsed() < PATIENCE + Duration::from_secs(2));
    };
    assert!(start.elapsed() >= PATIENCE);
    assert!(matches!(error, Error::Lost(_)), "{error}");
}

/// The core tries again only what was lost, and stops for good at the rest.
#[test]
fn every_reason_is_worth_another_try() {
    for code in [
        E_ACCESSDENIED,
        DXGI_ERROR_NOT_FOUND,
        DXGI_ERROR_SESSION_DISCONNECTED,
        DXGI_ERROR_NOT_CURRENTLY_AVAILABLE,
        DXGI_ERROR_UNSUPPORTED,
        DXGI_ERROR_ACCESS_LOST,
    ] {
        let error = explain(&code.into());
        assert!(matches!(error, Error::Lost(_)), "{code:?}: {error}");
    }
}

#[test]
fn a_driver_that_restarted_is_said_at_once() {
    let mut capture = still(vec![Step::Drawn(A), Step::Fail(DXGI_ERROR_DEVICE_REMOVED)]);
    assert_eq!(next(&mut capture), Some(all(A)));
    let error = capture.next_frame(SOON).unwrap_err();
    assert!(matches!(error, Error::Lost(_)), "{error}");
}

#[test]
fn a_busy_screen_keeps_to_the_pace() {
    let mut capture = capture(DXGI_MODE_ROTATION_IDENTITY, 50, true, Vec::new());
    let start = Instant::now();
    let mut frames = 0;
    while start.elapsed() < Duration::from_secs(1) {
        frames += i32::from(next(&mut capture).is_some());
    }
    // Fewer on a busy machine, but never more.
    assert!((25..=51).contains(&frames), "{frames}");
}
