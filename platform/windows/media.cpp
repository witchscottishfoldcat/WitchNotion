#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "../native.h"
#include <commctrl.h>
#include <cstdio>
#include <cstring>
#include <shellapi.h>
#include <string>
#include <vector>
extern "C" void wn_media_file(Wn *, const char *);
static std::string dropped;
static std::string utf8(const wchar_t *s, int len) {
    int n = WideCharToMultiByte(CP_UTF8, 0, s, len, nullptr, 0, nullptr, nullptr);
    std::string result(n, 0);
    if (n)
        WideCharToMultiByte(CP_UTF8, 0, s, len, result.data(), n, nullptr, nullptr);
    return result;
}
static std::string pathOf(HDROP files) {
    UINT n = DragQueryFileW(files, 0, nullptr, 0);
    if (!n || n > 32767)
        return {};
    std::vector<wchar_t> s(n + 1);
    DragQueryFileW(files, 0, s.data(), n + 1);
    return utf8(s.data(), n);
}
static LRESULT CALLBACK handler(HWND w, UINT m, WPARAM a, LPARAM b, UINT_PTR id, DWORD_PTR) {
    if (m == WM_DROPFILES) {
        dropped = pathOf((HDROP)a);
        DragFinish((HDROP)a);
        InvalidateRect(w, nullptr, FALSE);
        return 0;
    }
    if (m == WM_NCDESTROY)
        RemoveWindowSubclass(w, handler, id);
    return DefSubclassProc(w, m, a, b);
}
extern "C" void wn_local_drops() {
    HWND w = GetActiveWindow();
    if (w && SetWindowSubclass(w, handler, 1, 0))
        DragAcceptFiles(w, TRUE);
}
extern "C" void wn_local_take_drop(Wn *e) {
    if (!dropped.empty()) {
        wn_media_file(e, dropped.c_str());
        dropped.clear();
    }
}
static bool put(UINT type, const void *data, size_t n) {
    if (!type || !n)
        return false;
    HGLOBAL m = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, n + 2);
    if (!m)
        return false;
    if (auto p = GlobalLock(m)) {
        memcpy(p, data, n);
        GlobalUnlock(m);
        if (SetClipboardData(type, m))
            return true;
    }
    GlobalFree(m);
    return false;
}
extern "C" int wn_local_clip(Wn *e, int k) {
    if (!OpenClipboard(GetActiveWindow()))
        return 0;
    struct Guard {
        ~Guard() { CloseClipboard(); }
    } guard;
    UINT custom = RegisterClipboardFormatW(L"local.witchcat.fragment.v1");
    UINT html = RegisterClipboardFormatW(L"HTML Format"),
         rtf = RegisterClipboardFormatW(L"Rich Text Format");
    if (k == 'V') {
        for (UINT type : {custom, html, rtf, RegisterClipboardFormatW(L"PNG"), (UINT)CF_DIB,
                          (UINT)CF_UNICODETEXT}) {
            HANDLE h = GetClipboardData(type);
            if (!h)
                continue;
            size_t n = GlobalSize(h);
            if (!n || n > 32 * 1024 * 1024)
                continue;
            auto p = (const uint8_t *)GlobalLock(h);
            if (!p)
                continue;
            bool ok = false;
            if (type == CF_UNICODETEXT) {
                auto s = (const wchar_t *)p;
                size_t len = 0;
                while (len < n / 2 && s[len])
                    len++;
                auto text = utf8(s, len);
                ok = wn_paste(e, (const uint8_t *)text.data(), text.size(), 0);
            } else if (type == custom || type == html || type == rtf) {
                while (n && !p[n - 1])
                    n--;
                ok = wn_paste(e, p, n, type == custom ? 1 : type == html ? 2 : 3);
            } else if (type == CF_DIB && n >= sizeof(BITMAPINFOHEADER)) {
                BITMAPINFOHEADER info;
                memcpy(&info, p, sizeof(info));
                BITMAPFILEHEADER header = {};
                header.bfType = 0x4d42;
                header.bfSize = n + sizeof(header);
                header.bfOffBits = sizeof(header) + info.biSize + 4 * info.biClrUsed;
                if (info.biSize == 40 && info.biCompression == BI_BITFIELDS)
                    header.bfOffBits += 12;
                std::vector<uint8_t> bytes(header.bfSize);
                memcpy(bytes.data(), &header, sizeof(header));
                memcpy(bytes.data() + sizeof(header), p, n);
                ok = wn_attach(e, bytes.data(), bytes.size());
            } else
                ok = wn_attach(e, p, n);
            GlobalUnlock(h);
            if (ok)
                return 1;
        }
        if (auto files = (HDROP)GetClipboardData(CF_HDROP)) {
            auto path = pathOf(files);
            if (!path.empty()) {
                wn_media_file(e, path.c_str());
                return 1;
            }
        }
        return 0;
    }
    size_t n = 0;
    auto bytes = wn_rich(e, &n);
    if (!n || !EmptyClipboard() || !put(custom, bytes, n))
        return 0;
    bytes = wn_text(e, &n, 1);
    int count = MultiByteToWideChar(CP_UTF8, 0, (const char *)bytes, n, nullptr, 0);
    std::wstring text(count, 0);
    if (count) {
        MultiByteToWideChar(CP_UTF8, 0, (const char *)bytes, n, text.data(), count);
        put(CF_UNICODETEXT, text.data(), count * 2);
    }
    bytes = wn_rtf(e, &n);
    put(rtf, bytes, n);
    bytes = wn_html(e, &n);
    if (n) {
        std::string start = "<html><body><!--StartFragment-->",
                    end = "<!--EndFragment--></body></html>";
        auto fmt = "Version:1.0\r\nStartHTML:%010zu\r\nEndHTML:%010zu\r\nStartFragment:%"
                   "010zu\r\nEndFragment:%010zu\r\n";
        char head[192];
        size_t z = 0, h = snprintf(head, sizeof(head), fmt, z, z, z, z);
        size_t a = h + start.size(), b = a + n;
        snprintf(head, sizeof(head), fmt, h, b + end.size(), a, b);
        auto data = std::string(head) + start + std::string((const char *)bytes, n) + end;
        put(html, data.data(), data.size());
    }
    bytes = wn_media_png(e, &n);
    if (n)
        put(RegisterClipboardFormatW(L"PNG"), bytes, n);
    wn_release_text(e);
    if (k == 'X')
        wn_key(e, BACKSPACE, 0);
    return 1;
}
