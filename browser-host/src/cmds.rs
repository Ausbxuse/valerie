//! Commands run on CEF's UI thread: open, resize, navigate, input, find, scripts, scheme, quit.

use super::*;

/// Also reports every copy in the page (`copy` replies): CEF's clipboard is
/// in-process under the headless platform, so a context-menu Copy, a page's own
/// Ctrl-c/execCommand copy and `navigator.clipboard.write{,Text}` reach the
/// system clipboard only through valerie.
///
/// Reports whether a text field has the focus, on every change (`edit` replies):
/// valerie's vim keys apply only outside text fields. CEF's
/// OnVirtualKeyboardRequested does not fire for keyboard/mouse focus on Linux.
pub(crate) fn focus_js() -> String {
    let r = wire::js_string(wire::REPLY);
    format!(
        "(function(){{if(window.__vfocus)return;window.__vfocus=1;const R={r};\
pub(crate) const ed=e=>{{if(!e)return false;if(e.isContentEditable)return true;const t=e.tagName;\
if(t==='TEXTAREA')return !e.readOnly&&!e.disabled;\
if(t==='INPUT'){{const ty=(e.type||'text').toLowerCase();return !['button','submit','reset','checkbox','radio','range','color','file','image','hidden'].includes(ty)&&!e.readOnly&&!e.disabled;}}\
return false;}};\
let last=null;const rep=()=>{{const v=ed(document.activeElement);if(v!==last){{last=v;console.log(R+'edit\\n'+(v?'1':'0'));}}}};\
pub(crate) const nov=m=>{{if(!m||!m.error||m.error.code!==4)return;const u=m.currentSrc||m.src;if(u&&/^(https?|file):/.test(u)&&m.__vnov!==u){{m.__vnov=u;console.log(R+'novideo\\n'+u);}}}};\
pub(crate) const nova=()=>document.querySelectorAll('video,audio').forEach(nov);\
document.addEventListener('error',e=>{{const t=e.target;nov(t&&t.tagName==='SOURCE'?t.parentElement:t);}},true);\
nova();setTimeout(nova,1000);setTimeout(nova,3000);\
pub(crate) const cp=s=>{{if(s)console.log(R+'copy\\n'+s);}};let pend=null;\
pub(crate) const sel=()=>{{const a=document.activeElement;if(a&&(a.tagName==='INPUT'||a.tagName==='TEXTAREA')&&typeof a.selectionStart==='number')return a.value.substring(a.selectionStart,a.selectionEnd);return String(window.getSelection()||'');}};\
pub(crate) const oncp=()=>{{pend=sel();setTimeout(()=>{{const s=pend;pend=null;cp(s);}},0);}};\
pub(crate) const late=e=>{{if(e.defaultPrevented&&e.clipboardData){{const d=e.clipboardData.getData('text/plain');if(d)pend=d;}}}};\
for(const k of ['copy','cut']){{document.addEventListener(k,oncp,true);window.addEventListener(k,late,false);}}\
pub(crate) const C=navigator.clipboard;if(C){{const wt=C.writeText&&C.writeText.bind(C),w=C.write&&C.write.bind(C);\
if(wt)C.writeText=t=>{{cp(String(t));return wt(t).catch(()=>{{}});}};\
if(w)C.write=items=>{{try{{for(const i of items)if(i.types.includes('text/plain'))i.getType('text/plain').then(b=>b.text()).then(cp);}}catch(_){{}}return w(items).catch(()=>{{}});}};}}\
document.addEventListener('focusin',rep,true);document.addEventListener('focusout',()=>setTimeout(rep,0),true);rep();}})();"
    )
}

/// Link hints and text selection on a page that keeps a hidden box focused for its own keys.
pub(crate) fn keytrap_js() -> String {
    format!("{}({});", include_str!("keytrap.js").trim_end(), wire::js_string(wire::REPLY))
}

// ---------------------------------------------------------------------------
// commands (UI thread)

pub(crate) static QUITTING: AtomicBool = AtomicBool::new(false);
pub(crate) static DARK: AtomicBool = AtomicBool::new(false);

pub(crate) fn apply_scheme(dark: bool) {
    DARK.store(dark, Ordering::Release);
    if let Some(ctx) = request_context_get_global_context() {
        ctx.set_chrome_color_scheme(if dark { ColorVariant::DARK } else { ColorVariant::LIGHT }, 0);
    }
    let hosts: Vec<BrowserHost> = BROWSERS.with_borrow(|m| m.values().filter_map(|(b, _)| b.host()).collect());
    for h in hosts {
        emulate_scheme(&h, dark);
    }
}

/// `prefers-color-scheme` for one browser. The Chrome colour scheme above does
/// not reach an Alloy off-screen page's media queries; DevTools' media
/// emulation does, live, and it holds across navigations.
pub(crate) fn emulate_scheme(host: &BrowserHost, dark: bool) {
    let (Some(mut params), Some(mut list), Some(mut feat)) = (dictionary_value_create(), list_value_create(), dictionary_value_create())
    else {
        return;
    };
    feat.set_string(Some(&"name".into()), Some(&"prefers-color-scheme".into()));
    feat.set_string(Some(&"value".into()), Some(&(if dark { "dark" } else { "light" }).into()));
    list.set_dictionary(0, Some(&mut feat));
    params.set_list(Some(&"features".into()), Some(&mut list));
    host.execute_dev_tools_method(0, Some(&"Emulation.setEmulatedMedia".into()), Some(&mut params));
}

/// Runs `f` on one browser with the `BROWSERS` borrow already released: CEF
/// calls can re-enter our handlers synchronously (`close_browser` runs
/// `on_before_close`, which borrows the map mutably), so no CEF call may be
/// made while the map is borrowed.
pub(crate) fn with_host(id: Id, f: impl FnOnce(&Browser, &BrowserHost, &Shared)) {
    let Some((b, v)) = BROWSERS.with_borrow(|m| m.get(&id).cloned()) else { return };
    if let Some(h) = b.host() {
        f(&b, &h, &v);
    }
}

pub(crate) fn mouse_event(x: i32, y: i32, mods: u32) -> MouseEvent {
    MouseEvent { x, y, modifiers: mods }
}

pub(crate) fn drain() {
    loop {
        let Some(c) = inbox().lock().unwrap().pop_front() else { return };
        run(c);
    }
}

pub(crate) fn run(c: Cmd) {
    let repaint = c.repaints();
    run_cmd(c);
    if let Some(id) = repaint {
        with_host(id, |_, host, _| host.invalidate(PaintElementType::VIEW));
    }
}

pub(crate) fn run_cmd(c: Cmd) {
    match c {
        Cmd::Open { id, url, w, h, scale } => {
            if BROWSERS.with_borrow(|m| m.contains_key(&id)) {
                return;
            }
            let view: Shared = Arc::new(Mutex::new(View { w, h, scale, ..Default::default() }));
            let hh = H { id, view: view.clone() };
            let mut client = ClientImpl::new(
                Render::new(hh.clone()),
                Display::new(hh.clone()),
                Load::new(hh.clone()),
                Life::new(hh.clone()),
                Find::new(hh),
            );
            let info = WindowInfo {
                windowless_rendering_enabled: 1,
                shared_texture_enabled: dmabuf_on() as _,
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            // opaque white under pages that paint no background (CEF's OSR default
            // is transparent, which would show valerie's glass through them)
            let settings = BrowserSettings { windowless_frame_rate: max_fps(), background_color: 0xFFFF_FFFF, ..Default::default() };
            let url = wire::normalize_url(&url);
            match browser_host_create_browser_sync(
                Some(&info),
                Some(&mut client),
                Some(&url.as_str().into()),
                Some(&settings),
                None,
                None,
            ) {
                Some(b) => {
                    if let Some(h) = b.host() {
                        emulate_scheme(&h, DARK.load(Ordering::Acquire));
                        apply_zoom(&h, scale);
                    }
                    BROWSERS.with_borrow_mut(|m| m.insert(id, (b, view)));
                }
                None => emit(Event::Error { msg: format!("could not create browser {id}") }),
            }
        }
        c => run_page_cmd(c),
    }
}

/// Commands on one page: size, navigation, focus, visibility, rate.
pub(crate) fn run_page_cmd(c: Cmd) {
    match c {
        Cmd::Resize { id, w, h, scale } => with_host(id, |_, host, v| {
            let changed_scale = {
                let mut v = v.lock().unwrap();
                let s = (v.scale - scale).abs() > f32::EPSILON;
                v.w = w;
                v.h = h;
                v.scale = scale;
                s
            };
            if changed_scale {
                host.notify_screen_info_changed();
                apply_zoom(host, scale);
            }
            host.was_resized();
        }),
        Cmd::Navigate { id, url } => with_host(id, |b, _, _| {
            if let Some(f) = b.main_frame() {
                f.load_url(Some(&wire::normalize_url(&url).as_str().into()));
            }
        }),
        Cmd::Back { id } => with_host(id, |b, _, _| b.go_back()),
        Cmd::Forward { id } => with_host(id, |b, _, _| b.go_forward()),
        Cmd::Reload { id } => with_host(id, |b, _, _| b.reload()),
        Cmd::Stop { id } => with_host(id, |b, _, _| b.stop_load()),
        Cmd::Close { id } => with_host(id, |_, host, _| host.close_browser(1)),
        Cmd::Focus { id, on } => with_host(id, |_, host, _| host.set_focus(on as _)),
        Cmd::Hidden { id, hidden } => with_host(id, |_, host, _| host.was_hidden(hidden as _)),
        Cmd::Rate { id, fps } => with_host(id, |_, host, _| host.set_windowless_frame_rate(fps.clamp(1, max_fps() as u32) as _)),
        c => run_input_cmd(c),
    }
}

/// "Replace nothing" for input-method text (`CefRange::InvalidRange`). CEF drops the whole call,
/// without an error, when the range is null.
const NO_RANGE: Range = Range { from: u32::MAX, to: u32::MAX };

/// Keys, mouse, wheel and input-method text.
pub(crate) fn run_input_cmd(c: Cmd) {
    match c {
        Cmd::Key { id, kind, code, ch, mods } => with_host(id, |_, host, _| {
            let type_ = match kind {
                KeyKind::Down => KeyEventType::RAWKEYDOWN,
                KeyKind::Up => KeyEventType::KEYUP,
                KeyKind::Char => KeyEventType::CHAR,
            };
            let ev = KeyEvent {
                size: std::mem::size_of::<sys::_cef_key_event_t>(),
                type_,
                modifiers: mods,
                windows_key_code: code,
                native_key_code: 0,
                is_system_key: 0,
                character: ch,
                unmodified_character: ch,
                focus_on_editable_field: 0,
            };
            host.send_key_event(Some(&ev));
        }),
        Cmd::Mouse { id, x, y, button, up, clicks, mods } => with_host(id, |_, host, v| {
            let k = emul_k(v.lock().unwrap().scale);
            let ev = mouse_event((x as f32 * k).round() as i32, (y as f32 * k).round() as i32, mods);
            match button {
                None => host.send_mouse_move_event(Some(&ev), 0),
                Some(b) => {
                    let t = match b {
                        Button::Left => MouseButtonType::LEFT,
                        Button::Middle => MouseButtonType::MIDDLE,
                        Button::Right => MouseButtonType::RIGHT,
                    };
                    host.send_mouse_click_event(Some(&ev), t, up as _, clicks.max(1));
                }
            }
        }),
        Cmd::MouseLeave { id } => with_host(id, |_, host, _| host.send_mouse_move_event(Some(&mouse_event(-1, -1, 0)), 1)),
        Cmd::Wheel { id, x, y, dx, dy, mods } => {
            with_host(id, |_, host, v| {
                let k = emul_k(v.lock().unwrap().scale);
                let r = |n: i32| (n as f32 * k).round() as i32;
                host.send_mouse_wheel_event(Some(&mouse_event(r(x), r(y), mods)), r(dx), r(dy))
            })
        }
        Cmd::Commit { id, text } => with_host(id, |_, host, _| host.ime_commit_text(Some(&text.as_str().into()), Some(&NO_RANGE), 0)),
        Cmd::Preedit { id, text, cursor } => with_host(id, |_, host, _| {
            if text.is_empty() {
                host.ime_cancel_composition();
            } else {
                let sel = Range { from: cursor, to: cursor };
                host.ime_set_composition(Some(&text.as_str().into()), Some(&[]), Some(&NO_RANGE), Some(&sel));
            }
        }),
        c => run_other_cmd(c),
    }
}

/// Find, scripts, the colour scheme, quitting.
pub(crate) fn run_other_cmd(c: Cmd) {
    match c {
        Cmd::Find { id, text, forward, next } => {
            with_host(id, |_, host, _| host.find(Some(&text.as_str().into()), forward as _, 0, next as _))
        }
        Cmd::FindStop { id } => with_host(id, |_, host, _| host.stop_finding(1)),
        Cmd::Js { id, code } => with_host(id, |b, _, _| {
            if let Some(f) = b.main_frame() {
                f.execute_java_script(Some(&code.as_str().into()), Some(&"valerie://keys".into()), 0);
            }
        }),
        Cmd::JsFocused { id, code } => with_host(id, |b, _, _| {
            if let Some(f) = b.focused_frame().or_else(|| b.main_frame()) {
                f.execute_java_script(Some(&code.as_str().into()), Some(&"valerie://keys".into()), 0);
            }
        }),
        Cmd::Scheme { dark } => apply_scheme(dark),
        Cmd::Quit => {
            QUITTING.store(true, Ordering::Release);
            let hosts: Vec<BrowserHost> =
                BROWSERS.with_borrow(|m| m.values().filter_map(|(b, _)| b.host()).collect());
            if hosts.is_empty() {
                quit_message_loop();
            }
            for h in hosts {
                h.close_browser(1);
            }
            post_delayed_task(ThreadId::UI, Some(&mut QuitLoop::new()), 2000);
        }
        _ => {}
    }
}
