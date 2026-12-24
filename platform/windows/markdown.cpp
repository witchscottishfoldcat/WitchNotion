#include <windows.h>

#include <commdlg.h>
extern "C" size_t wn_md_dialog(int save, unsigned char *out, size_t cap) {
    wchar_t path[32768] = {};
    OPENFILENAMEW d = {};
    d.lStructSize = sizeof(d);
    d.hwndOwner = GetActiveWindow();
    d.lpstrFile = path;
    d.nMaxFile = 32768;
    d.lpstrFilter = L"Markdown\0*.md;*.markdown\0\0";
    d.lpstrDefExt = L"md";
    d.lpstrTitle = save ? L"Export Markdown copy (new file only)" : L"Open Markdown as local copy";
    d.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST |
              (save ? OFN_OVERWRITEPROMPT : OFN_FILEMUSTEXIST);
    if (!(save ? GetSaveFileNameW(&d) : GetOpenFileNameW(&d)))
        return 0;
    int n =
        WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, reinterpret_cast<char *>(out),
                            static_cast<int>(cap), nullptr, nullptr);
    return n > 0 ? static_cast<size_t>(n - 1) : 0;
}
