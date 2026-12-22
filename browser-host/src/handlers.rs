//! CEF's display, load, life-span and find handlers, favicons, and the client tying them together.

use super::*;

/// Fetches the page's icon (about 32 px) and sends it as a PNG. `rest`: the other
/// candidates, tried in order when this one cannot be fetched or decoded (sites list
/// an SVG first; CEF decodes PNG and ICO only).
pub(crate) fn fetch_icon(id: Id, mut urls: Vec<String>) {
    if urls.is_empty() {
        return;
    }
    let url = urls.remove(0);
    with_host(id, |_, host, _| host.download_image(Some(&url.as_str().into()), 1, 32, 0, Some(&mut Favicon::new(id, urls))));
}

wrap_download_image_callback! {
    pub(crate) struct Favicon {
        id: Id,
        rest: Vec<String>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            // CEF's C API wants both size out-parameters (null ones return nothing)
            let png = image
                .and_then(|i| {
                    let (mut w, mut h) = (0, 0);
                    i.as_png(1.0, 1, Some(&mut w), Some(&mut h))
                })
                .and_then(|p| {
                    let n = p.size();
                    let mut buf = vec![0u8; n];
                    (n > 0 && n <= 64 << 10 && p.data(Some(&mut buf), 0) == n).then_some(buf)
                });
            match png {
                Some(buf) => emit(Event::Favicon { id: self.id, png: wire::hex(&buf) }),
                None => fetch_icon(self.id, self.rest.clone()),
            }
        }
    }
}

wrap_display_handler! {
    pub(crate) struct Display {
        h: H,
    }

    impl DisplayHandler {
        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                emit(Event::Url { id: self.h.id, url: url.map(|u| u.to_string()).unwrap_or_default() });
            }
        }

        /// The page's icons: fetch the first (about 32 px) and send it as a PNG.
        fn on_favicon_urlchange(&self, _browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            // read the borrowed list in place (a clone of it comes out empty)
            let all: Vec<String> = icon_urls
                .map(|l| {
                    let raw: *mut sys::_cef_string_list_t = l.into();
                    let mut out = Vec::new();
                    if !raw.is_null() {
                        unsafe {
                            for i in 0..cef_dll_sys::cef_string_list_size(raw) {
                                let mut v: sys::_cef_string_utf16_t = std::mem::zeroed();
                                if cef_dll_sys::cef_string_list_value(raw, i, &mut v) > 0 {
                                    out.push(CefString::from(std::ptr::from_ref(&v)).to_string());
                                }
                            }
                        }
                    }
                    out
                })
                .unwrap_or_default();
            // the page's own links first, the default /favicon.ico last
            let (def, mut links): (Vec<String>, Vec<String>) = all.into_iter().partition(|u| u.ends_with("/favicon.ico"));
            links.extend(def);
            let id = self.h.id;
            if links.is_empty() {
                emit(Event::Favicon { id, png: String::new() }); // the page has none
            } else {
                fetch_icon(id, links);
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            emit(Event::Title { id: self.h.id, title: title.map(|t| t.to_string()).unwrap_or_default() });
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let Some(m) = message.map(|m| m.to_string()) else { return 0 };
            let Some(rest) = m.strip_prefix(wire::REPLY) else { return 0 };
            let (tag, text) = rest.split_once('\n').unwrap_or((rest, ""));
            if tag == "edit" {
                emit(Event::Editable { id: self.h.id, on: text == "1" });
            } else {
                emit(Event::Reply { id: self.h.id, tag: tag.to_string(), text: text.to_string() });
            }
            1
        }

        fn on_cursor_change(
            &self,
            _browser: Option<&mut Browser>,
            _cursor: ::std::os::raw::c_ulong,
            type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> ::std::os::raw::c_int {
            emit(Event::Cursor { id: self.h.id, kind: cursor_name(type_).into() });
            1
        }
    }
}

wrap_load_handler! {
    pub(crate) struct Load {
        h: H,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if dmabuf_on() {
                // a new origin starts at zoom 0: put the scale back
                if let Some(h) = _browser.as_ref().and_then(|b| b.host()) {
                    apply_zoom(&h, self.h.view.lock().unwrap().scale);
                }
            }
            emit(Event::Loading {
                id: self.h.id,
                loading: is_loading != 0,
                back: can_go_back != 0,
                forward: can_go_forward != 0,
            });
        }

        /// Every frame that loads gets the focus tracker (`Event::Editable`) and the key trap's script.
        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: ::std::os::raw::c_int) {
            if let Some(f) = frame {
                f.execute_java_script(Some(&focus_js().as_str().into()), Some(&"valerie://focus".into()), 0);
                f.execute_java_script(Some(&keytrap_js().as_str().into()), Some(&"valerie://keytrap".into()), 0);
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            let code: i32 = error_code.get_raw() as i32;
            // ERR_ABORTED: a navigation replaced by another (or a download)
            if code == -3 {
                return;
            }
            emit(Event::LoadError {
                id: self.h.id,
                url: failed_url.map(|u| u.to_string()).unwrap_or_default(),
                code,
                text: error_text.map(|t| t.to_string()).unwrap_or_default(),
            });
        }
    }
}

wrap_life_span_handler! {
    pub(crate) struct Life {
        h: H,
    }

    impl LifeSpanHandler {
        /// No windows: a link that wants a new tab (`target=_blank`, a middle click,
        /// `window.open` without features) becomes a tab of this column; a popup with
        /// window features (an OAuth sign-in) loads in the page that asked.
        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let tab = target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB || target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            if tab && let Some(url) = target_url {
                emit(Event::NewTab { id: self.h.id, url: url.to_string(), foreground: target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB });
            } else if let (Some(b), Some(url)) = (browser, target_url)
                && let Some(f) = b.main_frame()
            {
                f.load_url(Some(url));
            }
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let id = self.h.id;
            let empty = BROWSERS.with_borrow_mut(|m| {
                m.remove(&id);
                m.is_empty()
            });
            if empty && QUITTING.load(Ordering::Acquire) {
                quit_message_loop();
            }
        }
    }
}

wrap_find_handler! {
    pub(crate) struct Find {
        h: H,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            final_update: ::std::os::raw::c_int,
        ) {
            emit(Event::Found { id: self.h.id, count, current: active_match_ordinal, last: final_update != 0 });
        }
    }
}

wrap_client! {
    pub(crate) struct ClientImpl {
        render: RenderHandler,
        display: DisplayHandler,
        load: LoadHandler,
        life: LifeSpanHandler,
        find: FindHandler,
    }

    impl Client {
        fn render_handler(&self) -> Option<RenderHandler> {
            Some(self.render.clone())
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(self.display.clone())
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(self.load.clone())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(self.life.clone())
        }
        fn find_handler(&self) -> Option<FindHandler> {
            Some(self.find.clone())
        }
    }
}
