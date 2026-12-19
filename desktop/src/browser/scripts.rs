//! Scripts the browser column runs in the page: link hints, the first text input's focus,
//! leaving a text input, the scrollbar's look, and reading the selection; each answers as a console reply.

use browser_wire::{REPLY, js_string};

/// Link hints: labels on every visible clickable thing; `window.__vh.key(c)` narrows, and a
/// unique label clicks it (or focuses an input; with `new`, reports a link to open in a new
/// tab). Replies tagged `hints`: `shown:N`, `more`, `clicked`, `focus`, `open:URL`, `none`.
pub fn hints_js(new: bool) -> String {
    format!(
        r#"(function(){{
const R={reply};
if(window.__vh)window.__vh.clear();
const chars="sadfjklewcmpgh";
const q='a[href],button,input:not([type=hidden]):not([disabled]),select,textarea,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=option],[onclick],[contenteditable=""],[contenteditable=true],[tabindex]:not([tabindex="-1"])';
const vw=innerWidth,vh=innerHeight,vis=[];
for(const e of document.querySelectorAll(q)){{
 const r=e.getBoundingClientRect();
 if(r.width<2||r.height<2||r.bottom<0||r.right<0||r.top>vh||r.left>vw)continue;
 const st=getComputedStyle(e);
 if(st.visibility==='hidden'||st.opacity==='0')continue;
 const x=Math.min(Math.max(r.left+Math.min(r.width/2,12),0),vw-1),y=Math.min(Math.max(r.top+r.height/2,0),vh-1);
 const t=document.elementFromPoint(x,y);
 if(t&&!(e===t||e.contains(t)||t.contains(e)))continue;
 vis.push([e,r]);
}}
const n=chars.length;let len=1;while(Math.pow(n,len)<vis.length)len++;
const root=document.createElement('div');
root.style.cssText='position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;pointer-events:none';
const hs=vis.map(([e,r],i)=>{{
 let s='',k=i;for(let j=0;j<len;j++){{s=chars[k%n]+s;k=Math.floor(k/n);}}
 const d=document.createElement('div');d.textContent=s.toUpperCase();
 d.style.cssText='position:fixed;left:'+Math.max(r.left,0)+'px;top:'+Math.max(r.top,0)+'px;font:600 11px/1.35 ui-monospace,SFMono-Regular,monospace;padding:0 3px;border-radius:3px;background:#ffd76e;color:#1b1b1b;box-shadow:0 1px 2px rgba(0,0,0,.35);letter-spacing:.04em';
 root.appendChild(d);return {{e,s,d}};
}});
document.documentElement.appendChild(root);
let typed='';
window.__vh={{clear(){{root.remove();window.__vh=null;}},key(c){{
 typed+=c.toLowerCase();const m=hs.filter(h=>h.s.startsWith(typed));
 for(const h of hs)h.d.style.display=h.s.startsWith(typed)?'':'none';
 if(!m.length){{this.clear();console.log(R+'hints\nnone');return;}}
 if(m.length>1||m[0].s!==typed){{console.log(R+'hints\nmore');return;}}
 const e=m[0].e;this.clear();
 if({new}&&e.href){{console.log(R+'hints\nopen:'+e.href);return;}}
 const tag=e.tagName;
 if(tag==='INPUT'||tag==='TEXTAREA'||tag==='SELECT'||e.isContentEditable){{e.focus();console.log(R+'hints\nfocus');return;}}
 e.focus();e.click();console.log(R+'hints\nclicked');
}}}};
console.log(R+'hints\n'+(hs.length?'shown:'+hs.length:'none'));
if(!hs.length)window.__vh.clear();
}})();"#,
        reply = js_string(REPLY),
        new = if new { "true" } else { "false" },
    )
}

/// `gi`: focus the first text input on screen, else the first in the page (scrolled to).
/// Replies `gi` with `focus` or `none`.
pub fn focus_input_js() -> String {
    format!(
        "(function(){{const q='input:not([type=hidden]):not([type=button]):not([type=submit]):not([type=checkbox]):not([type=radio]):not([type=reset]):not([type=image]):not([type=file]):not([disabled]):not([readonly]),textarea:not([disabled]):not([readonly]),[contenteditable=\"\"],[contenteditable=true]';\
         const all=[...document.querySelectorAll(q)].filter(e=>{{const r=e.getBoundingClientRect();return r.width>0&&r.height>0;}});\
         let e=all.find(e=>{{const r=e.getBoundingClientRect();return r.bottom>0&&r.top<innerHeight;}});\
         if(!e&&all.length){{e=all[0];e.scrollIntoView({{block:'center'}});}}\
         if(e)e.focus();\
         console.log({reply}+'gi\\n'+(e&&document.activeElement===e?'focus':'none'));}})();",
        reply = js_string(REPLY),
    )
}

/// A thin grey scrollbar on a clear track (Chromium's own is a white track with arrow
/// buttons), unless the page styles its own: a constructed sheet in a cascade layer.
pub const SCROLLBAR_JS: &str = "(function(){const h=document.documentElement;if(!h||window.__vsb)return;const c=getComputedStyle(h);if(c.scrollbarColor!=='auto'||c.scrollbarWidth!=='auto')return;window.__vsb=1;try{const s=new CSSStyleSheet();s.replaceSync('@layer valerie-scrollbar{::-webkit-scrollbar{width:10px;height:10px;background:transparent}::-webkit-scrollbar-thumb{background:rgba(128,128,128,.45);background-clip:padding-box;border:2px solid transparent;border-radius:5px}::-webkit-scrollbar-track,::-webkit-scrollbar-corner{background:transparent}::-webkit-scrollbar-button{display:none;width:0;height:0}}');document.adoptedStyleSheets=[...document.adoptedStyleSheets,s];}catch(e){h.style.scrollbarColor='rgba(128,128,128,.45) transparent';h.style.scrollbarWidth='thin';}})();";

pub const BLUR_JS: &str =
    "(function(){const a=document.activeElement;if(a&&a!==document.body)a.blur();})();";

pub const HINTS_CLEAR_JS: &str = "window.__vh&&window.__vh.clear();";

pub fn hints_key_js(c: char) -> String {
    format!(
        "window.__vh&&window.__vh.key({});",
        js_string(&c.to_string())
    )
}

/// The selection (in the page, or inside the focused text input) as a reply tagged `tag`: `copy`
/// (Ctrl-c writes it to the system clipboard; CEF's own clipboard is in-process) or `ga`.
pub fn selection_js(tag: &str) -> String {
    format!(
        "(function(){{const a=document.activeElement;let s='';\
         if(a&&(a.tagName==='INPUT'||a.tagName==='TEXTAREA')&&typeof a.selectionStart==='number')s=a.value.substring(a.selectionStart,a.selectionEnd);\
         else s=String(window.getSelection()||'');\
         console.log({reply}+{tag}+'\\n'+s);}})();",
        reply = js_string(REPLY),
        tag = js_string(tag),
    )
}

/// `gp`: the page's first video's address (else the page's own) as a reply tagged `gp`.
pub fn video_js() -> String {
    format!(
        "(function(){{const v=document.querySelector('video');\
         console.log({reply}+'gp\\n'+(v&&(v.currentSrc||v.src)||location.href));}})();",
        reply = js_string(REPLY),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_quote_their_strings() {
        assert_eq!(hints_key_js('"'), "window.__vh&&window.__vh.key(\"\\\"\");");
        assert!(focus_input_js().contains("'focus':'none'"));
        let tagged = format!("{}+'\\n'", js_string("copy"));
        assert!(selection_js("copy").contains(&tagged));
        assert!(video_js().contains("'gp\\n'"));
        assert!(hints_js(false).contains("'hints\\nclicked'"));
    }
}
