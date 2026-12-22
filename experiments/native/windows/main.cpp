#include "../../../WitchUI/native/windows/renderer.h"
#include "../native.h"
#include <imm.h>
#include <shellapi.h>
struct Host : WuiRenderer {
    Wn *e = wn_new();
    unsigned frames = 0;
    wchar_t high = 0;
    ~Host() { wn_free(e); }
    bool ready() {
        if (!WuiRenderer::ready()) return false;
        if (image) return true;
        canvas->CreateBitmap(D2D1::SizeU(1120, 164), wn_image(), 1120 * 4,
                             D2D1::BitmapProperties(D2D1::PixelFormat(
                                 DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)),
                             &image);
        return true;
    }
    void frame(int event) {
        RECT r;
        GetClientRect(hwnd, &r);
        draw = event == PAINT;
        wn_frame(
            e, this, [](void *p, Draw *d) { ((Host *)p)->run(*d); }, r.right / scale,
            r.bottom / scale, x, y, event, GetKeyState(VK_SHIFT) < 0);
        draw = false;
    }
    void update() {
        frame(PREPARE);
        InvalidateRect(hwnd, NULL, FALSE);
    }
    void input(const wstring &s, int mark = 0, int caret = 0) {
        int n = WideCharToMultiByte(CP_UTF8, 0, s.c_str(), s.size(), NULL, 0, NULL, NULL);
        string u(n, ' ');
        if (n)
            WideCharToMultiByte(CP_UTF8, 0, s.c_str(), s.size(), u.data(), n, NULL, NULL);
        wn_input(e, (const uint8_t *)u.data(), n, mark, -1, 0, caret);
        update();
    }
    void position(HIMC im) {
        Info i = wn_info(e);
        POINT pt = {(LONG)(i.x * scale), (LONG)((i.y + i.h) * scale)};
        CANDIDATEFORM f = {0, CFS_CANDIDATEPOS, pt, {}};
        ImmSetCandidateWindow(im, &f);
        COMPOSITIONFORM c = {CFS_POINT, pt, {}};
        ImmSetCompositionWindow(im, &c);
    }
    bool drop(HDROP files) {
        UINT n = DragQueryFileW(files, 0, nullptr, 0);
        if (!n)
            return false;
        std::vector<wchar_t> path(n + 1);
        DragQueryFileW(files, 0, path.data(), n + 1);
        HANDLE f = CreateFileW(path.data(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                               FILE_ATTRIBUTE_NORMAL, nullptr);
        if (f == INVALID_HANDLE_VALUE)
            return false;
        HANDLE map = CreateFileMappingW(f, nullptr, PAGE_READONLY, 0, 0, nullptr);
        bool ok = false;
        if (map) {
            LARGE_INTEGER sz;
            auto p = (const uint8_t *)MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
            if (p) {
                if (GetFileSizeEx(f, &sz))
                    ok = wn_attach(e, p, sz.QuadPart);
                UnmapViewOfFile(p);
            }
            CloseHandle(map);
        }
        CloseHandle(f);
        return ok;
    }
    bool pasteImage() {
        if (auto files = (HDROP)GetClipboardData(CF_HDROP); files && drop(files))
            return true;
        UINT png = RegisterClipboardFormatW(L"PNG");
        for (UINT type : {png, (UINT)CF_DIB}) {
            auto mem = GetClipboardData(type);
            if (!mem)
                continue;
            size_t len = GlobalSize(mem);
            auto p = (const uint8_t *)GlobalLock(mem);
            if (!p)
                continue;
            bool ok = false;
            if (type == png)
                ok = wn_attach(e, p, len);
            else if (len >= sizeof(BITMAPINFOHEADER)) {
                BITMAPINFOHEADER info;
                memcpy(&info, p, sizeof(info));
                BITMAPFILEHEADER hdr = {};
                hdr.bfType = 0x4d42;
                hdr.bfSize = len + sizeof(hdr);
                hdr.bfOffBits = sizeof(hdr) + info.biSize + 4 * info.biClrUsed;
                if (info.biSize == 40 && info.biCompression == BI_BITFIELDS)
                    hdr.bfOffBits += 12;
                vector<uint8_t> v(len + sizeof(hdr));
                memcpy(v.data(), &hdr, sizeof(hdr));
                memcpy(v.data() + sizeof(hdr), p, len);
                ok = wn_attach(e, v.data(), v.size());
            }
            GlobalUnlock(mem);
            if (ok)
                return true;
        }
        return false;
    }
    void clipboard(int k) {
        if (!OpenClipboard(hwnd))
            return;
        UINT custom = RegisterClipboardFormatW(L"local.witchcat.fragment.v1");
        if (k == 'V') {
            auto h = GetClipboardData(custom);
            if (h) {
                auto data = (const uint8_t *)GlobalLock(h);
                if (data) {
                    size_t n = GlobalSize(h);
                    while (n && !data[n - 1])
                        --n;
                    bool ok = wn_paste(e, data, n, 1);
                    GlobalUnlock(h);
                    if (ok) {
                        CloseClipboard();
                        update();
                        return;
                    }
                }
            }
        }
        if (k == 'V') {
            HANDLE h = GetClipboardData(RegisterClipboardFormatW(L"HTML Format"));
            if (h) {
                auto p = (const uint8_t *)GlobalLock(h);
                if (p) {
                    size_t n = GlobalSize(h);
                    while (n && !p[n - 1])
                        --n;
                    bool ok = wn_paste(e, p, n, 2);
                    GlobalUnlock(h);
                    if (ok) {
                        CloseClipboard();
                        update();
                        return;
                    }
                }
            }
        }
        if (k == 'V') {
            HANDLE h = GetClipboardData(RegisterClipboardFormatW(L"Rich Text Format"));
            if (h) {
                auto data = (const uint8_t *)GlobalLock(h);
                if (data) {
                    size_t n = GlobalSize(h);
                    bool ok = wn_paste(e, data, n, 3);
                    GlobalUnlock(h);
                    if (ok) {
                        CloseClipboard();
                        update();
                        return;
                    }
                }
            }
        }
        if (k == 'V' && pasteImage()) {
            update();
        } else if (k == 'V') {
            auto mem = GetClipboardData(CF_UNICODETEXT);
            if (mem) {
                auto p = (wchar_t *)GlobalLock(mem);
                if (p) {
                    wstring s(p);
                    GlobalUnlock(mem);
                    int n = WideCharToMultiByte(CP_UTF8, 0, s.c_str(), s.size(), nullptr, 0,
                                                nullptr, nullptr);
                    string data(n, ' ');
                    WideCharToMultiByte(CP_UTF8, 0, s.c_str(), s.size(), data.data(), n, nullptr,
                                        nullptr);
                    if (wn_paste(e, (const uint8_t *)data.data(), data.size(), 0))
                        update();
                }
            }
        } else {
            size_t n;
            auto p = wn_text(e, &n, 1);
            {
                auto s = wide(p, n);
                size_t bytesAvailable;
                wn_rich(e, &bytesAvailable);
                if (!bytesAvailable) {
                    CloseClipboard();
                    return;
                }
                size_t bytes = (s.size() + 1) * sizeof(wchar_t);
                auto mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                if (mem) {
                    auto dest = GlobalLock(mem);
                    if (dest) {
                        memcpy(dest, s.c_str(), bytes);
                        GlobalUnlock(mem);
                        if (EmptyClipboard() && SetClipboardData(CF_UNICODETEXT, mem)) {
                            mem = nullptr;
                            auto put = [&](UINT fmt, const uint8_t *src, size_t len) {
                                HGLOBAL block = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, len + 1);
                                if (!block)
                                    return;
                                auto dst = GlobalLock(block);
                                if (dst) {
                                    memcpy(dst, src, len);
                                    GlobalUnlock(block);
                                    if (SetClipboardData(fmt, block))
                                        return;
                                }
                                GlobalFree(block);
                            };
                            size_t len;
                            auto src = wn_rich(e, &len);
                            put(custom, src, len);
                            src = wn_html(e, &len);
                            if (len) {
                                string start = "<html><body><!--StartFragment-->",
                                       end = "<!--EndFragment--></body></html>";
                                const char *fmt =
                                    "Version:1.0\r\nStartHTML:%010zu\r\nEndHTML:%"
                                    "010zu\r\nStartFragment:%010zu\r\nEndFragment:%010zu\r\n";
                                char hdr[192];
                                size_t z = 0;
                                size_t n = snprintf(hdr, sizeof(hdr), fmt, z, z, z, z);
                                size_t a = n + start.size(), b = a + len;
                                snprintf(hdr, sizeof(hdr), fmt, n, b + end.size(), a, b);
                                string html =
                                    string(hdr) + start + string((const char *)src, len) + end;
                                put(RegisterClipboardFormatW(L"HTML Format"),
                                    (const uint8_t *)html.data(), html.size());
                            }
                            src = wn_rtf(e, &len);
                            put(RegisterClipboardFormatW(L"Rich Text Format"), src, len);
                            if (k == 'X') {
                                wn_key(e, BACKSPACE, 0);
                                update();
                            }
                        }
                    }
                    if (mem)
                        GlobalFree(mem);
                }
            }
        }
        wn_release_text(e);
        CloseClipboard();
    }
    LRESULT handle(UINT m, WPARAM k, LPARAM l) {
        switch (m) {
        case WM_DROPFILES: {
            HDROP files = (HDROP)k;
            POINT pt;
            if (DragQueryPoint(files, &pt)) {
                x = pt.x / scale;
                y = pt.y / scale;
                if (y >= 50) {
                    frame(CLICK);
                    frame(RELEASE);
                    if (drop(files))
                        update();
                }
            }
            DragFinish(files);
            return 0;
        }
        case WM_PAINT: {
            PAINTSTRUCT ps;
            BeginPaint(hwnd, &ps);
            if (ready()) {
                canvas->BeginDraw();
                canvas->Clear(D2D1::ColorF(0xffffff));
                frame(PAINT);
                if (FAILED(canvas->EndDraw())) {
                    reset();
                    InvalidateRect(hwnd, NULL, FALSE);
                } else {
                    frames++;
                }
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        case WM_ERASEBKGND:
            return 1;
        case WM_SIZE:
            if (canvas && LOWORD(l) && HIWORD(l))
                canvas->Resize(D2D1::SizeU(LOWORD(l), HIWORD(l)));
            InvalidateRect(hwnd, NULL, FALSE);
            return 0;
        case WM_DPICHANGED: {
            scale = HIWORD(k) / 96.f;
            reset();
            RECT *r = (RECT *)l;
            SetWindowPos(hwnd, NULL, r->left, r->top, r->right - r->left, r->bottom - r->top,
                         SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        case WM_GETMINMAXINFO:
            ((MINMAXINFO *)l)->ptMinTrackSize = {(LONG)(730 * scale), (LONG)(520 * scale)};
            return 0;
        case WM_MOUSEWHEEL:
            wn_scroll(e, -GET_WHEEL_DELTA_WPARAM(k) * .8f);
            InvalidateRect(hwnd, NULL, FALSE);
            return 0;
        case WM_LBUTTONDBLCLK:
        case WM_LBUTTONDOWN:
        case WM_LBUTTONUP:
        case WM_MOUSEMOVE: {
            x = GET_X_LPARAM(l) / scale;
            y = GET_Y_LPARAM(l) / scale;
            if (m == WM_LBUTTONDOWN || m == WM_LBUTTONDBLCLK) {
                SetFocus(hwnd);
                if ((k & MK_CONTROL) || m == WM_LBUTTONDBLCLK) {
                    frame(5);
                    size_t len;
                    auto p = wn_link(e, &len);
                    if (len) {
                        auto url = wide(p, len);
                        ShellExecuteW(hwnd, L"open", url.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
                        return 0;
                    }
                }
                SetCapture(hwnd);
                frame(CLICK);
                if (m == WM_LBUTTONDBLCLK)
                    wn_key(e, 34, 0);
            }
            if (m == WM_LBUTTONUP) {
                ReleaseCapture();
                frame(RELEASE);
            }
            if (m == WM_MOUSEMOVE && k & MK_LBUTTON)
                frame(DRAG);
            if (m != WM_MOUSEMOVE || k & MK_LBUTTON)
                update();
            else
                InvalidateRect(hwnd, NULL, FALSE);
            return 0;
        }
        case WM_IME_STARTCOMPOSITION: {
            auto im = ImmGetContext(hwnd);
            if (im) {
                position(im);
                ImmReleaseContext(hwnd, im);
            }
            return 0;
        }
        case WM_IME_COMPOSITION: {
            auto im = ImmGetContext(hwnd);
            if (!im)
                break;
            if (l & (GCS_RESULTSTR | GCS_COMPSTR)) {
                DWORD id = (l & GCS_RESULTSTR) ? GCS_RESULTSTR : GCS_COMPSTR;
                LONG n = ImmGetCompositionStringW(im, id, NULL, 0);
                if (n >= 0) {
                    wstring s(n / 2, 0);
                    if (n)
                        ImmGetCompositionStringW(im, id, s.data(), n);
                    input(s, id == GCS_COMPSTR,
                          ImmGetCompositionStringW(im, GCS_CURSORPOS, NULL, 0));
                }
            }
            position(im);
            ImmReleaseContext(hwnd, im);
            return 0;
        }
        case WM_IME_ENDCOMPOSITION:
            if (wn_info(e).marked >= 0) {
                wn_key(e, CANCEL_KEY, 0);
                update();
            }
            return 0;
        case WM_KEYDOWN: {
            if (k == VK_PROCESSKEY)
                break;
            int cmd = 0;
            bool shift = GetKeyState(VK_SHIFT) < 0;
            if (GetKeyState(VK_CONTROL) < 0) {
                if (k == 'X' || k == 'V' || k == 'C') {
                    clipboard(k);
                    return 0;
                }
                cmd = k == VK_RETURN      ? (shift ? 36 : 30)
                      : k == VK_OEM_4     ? 31
                      : k == VK_OEM_6     ? 32
                      : k == 'Z'          ? (shift ? REDO_KEY : UNDO_KEY)
                      : k == 'Y'          ? REDO_KEY
                      : k == 'A'          ? SELECTALL
                      : k == 'K'          ? 27
                      : k == VK_OEM_PLUS  ? 28
                      : k == VK_OEM_MINUS ? 29
                      : k == 'M'          ? 26
                      : k == 'B'          ? BOLD
                      : k == 'U'          ? 19
                      : k == 'S'          ? 20
                      : k == 'E'          ? 21
                      : k == 'I'          ? ITALIC
                      : k == 'H'          ? HIGHLIGHT
                                          : 0;
            } else
                switch (k) {
                case VK_LEFT:
                    cmd = LEFT;
                    break;
                case VK_RIGHT:
                    cmd = RIGHT;
                    break;
                case VK_UP:
                    cmd = UP;
                    break;
                case VK_DOWN:
                    cmd = DOWN;
                    break;
                case VK_HOME:
                    cmd = HOME_KEY;
                    break;
                case VK_END:
                    cmd = END_KEY;
                    break;
                case VK_RETURN:
                    cmd = shift ? 33 : RETURN_KEY;
                    break;
                case VK_BACK:
                    cmd = BACKSPACE;
                    break;
                case VK_DELETE:
                    cmd = DEL_KEY;
                    break;
                case VK_ESCAPE:
                    cmd = CANCEL_KEY;
                    break;
                case VK_TAB:
                    cmd = TAB_KEY;
                    break;
                }
            if (cmd) {
                wn_key(e, cmd, shift);
                update();
                return 0;
            }
            break;
        }
        case WM_CHAR:
            if (k >= 32 && k != 127) {
                if (k >= 0xd800 && k <= 0xdbff) {
                    high = k;
                    return 0;
                }
                wstring s;
                if (high && k >= 0xdc00 && k <= 0xdfff)
                    s += high;
                high = 0;
                s += (wchar_t)k;
                input(s);
            }
            return 0;
        case WM_SETFOCUS:
        case WM_KILLFOCUS:
            InvalidateRect(hwnd, NULL, FALSE);
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        }
        return DefWindowProcW(hwnd, m, k, l);
    }
};
static LRESULT CALLBACK procedure(HWND w, UINT m, WPARAM k, LPARAM l) {
    Host *h = (Host *)GetWindowLongPtrW(w, GWLP_USERDATA);
    if (m == WM_NCCREATE) {
        h = (Host *)((CREATESTRUCTW *)l)->lpCreateParams;
        h->hwnd = w;
        SetWindowLongPtrW(w, GWLP_USERDATA, (LONG_PTR)h);
    }
    return h ? h->handle(m, k, l) : DefWindowProcW(w, m, k, l);
}
// Invoked explicitly by CI on a desktop. The exit status separates missing
// presentation, invisible targets and text/model mismatches.
static int selfTest(Host &h) {
    auto present = [&]() {
        unsigned before = h.frames;
        UpdateWindow(h.hwnd);
        return before < h.frames;
    };
    if (!h.frames || !h.image || wn_info(h.e).total != 10000)
        return 10;
    for (size_t block : {11, 5009, 9969, 1009, 11}) {
        wn_jump(h.e, block);
        h.update();
        if (!present() || wn_info(h.e).h <= 0 || wn_info(h.e).active != block)
            return 11;
        for (int j = 0; j < 30; j++) {
            SendMessageW(h.hwnd, WM_CHAR, L'测', 1);
            if (!present())
                return 12;
        }
    }
    for (int j = 0; j < 80; j++) {
        wn_scroll(h.e, 208);
        InvalidateRect(h.hwnd, nullptr, FALSE);
        if (!present())
            return 13;
    }
    if (!wn_check(h.e, 2))
        return 14;
    wn_key(h.e, UNDO_KEY, 0);
    wn_key(h.e, REDO_KEY, 0);
    return wn_check(h.e, 2) ? 0 : 15;
}
int WINAPI WinMain(HINSTANCE inst, HINSTANCE, LPSTR args, int show) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    Host h;
    if (!h.init())
        return 1;
    h.scale = GetDpiForSystem() / 96.f;
    WNDCLASSW cls = {};
    cls.style = CS_DBLCLKS;
    cls.hInstance = inst;
    cls.lpszClassName = L"WitchPaper";
    cls.lpfnWndProc = procedure;
    cls.hCursor = LoadCursor(NULL, IDC_IBEAM);
    if (!RegisterClassW(&cls))
        return 2;
    RECT rect = {0, 0, (LONG)(1040 * h.scale), (LONG)(817 * h.scale)};
    AdjustWindowRectExForDpi(&rect, WS_OVERLAPPEDWINDOW, FALSE, 0, GetDpiForSystem());
    HWND win = CreateWindowW(cls.lpszClassName, L"WitchNotion · WitchUI", WS_OVERLAPPEDWINDOW,
                             CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left,
                             rect.bottom - rect.top, NULL, NULL, inst, &h);
    if (!win)
        return 3;
    DragAcceptFiles(win, TRUE);
    ShowWindow(win, show);
    UpdateWindow(win);
    if (args && string(args) == "--self-test") {
        int status = selfTest(h);
        DestroyWindow(win);
        return status;
    }
    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
