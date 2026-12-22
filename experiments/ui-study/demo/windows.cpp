#include "d2d.h"
struct QueueHost: Host {
    void *queue=queue_new();
    float motion=0;
    bool click=false;
    ~QueueHost() { queue_free(queue); }
    LRESULT onMessage(UINT msg,WPARAM key,LPARAM param) {
        switch(msg) {
        case WM_LBUTTONDOWN:
            x=GET_X_LPARAM(param)/scale;
            y=GET_Y_LPARAM(param)/scale;
            click=true;
            InvalidateRect(hwnd,nullptr,FALSE);
            UpdateWindow(hwnd);
            return 0;
        case WM_MOUSEWHEEL:
            motion-=GET_WHEEL_DELTA_WPARAM(key)*72.f/WHEEL_DELTA;
            InvalidateRect(hwnd,nullptr,FALSE);
            return 0;
        case WM_SIZE:
            reset();
            InvalidateRect(hwnd,nullptr,FALSE);
            return 0;
        case WM_DPICHANGED: {
            scale=LOWORD(key)/96.f;
            reset();
            RECT *r=(RECT*)param;
            SetWindowPos(hwnd,nullptr,r->left,r->top,r->right-r->left,r->bottom-r->top,SWP_NOZORDER|SWP_NOACTIVATE);
            InvalidateRect(hwnd,nullptr,FALSE);
            return 0;
        }
        case WM_PAINT: {
            PAINTSTRUCT ps;
            BeginPaint(hwnd,&ps);
            if(ready()) {
                RECT r;
                GetClientRect(hwnd,&r);
                canvas->BeginDraw();
                draw=true;
                queue_frame(queue,this,[](void *ctx,Draw *d){static_cast<QueueHost*>(ctx)->run(*d);},
                            r.right/scale,r.bottom/scale,x,y,motion,click);
                click=false;
                motion=0;
                draw=false;
                if(FAILED(canvas->EndDraw())) {reset(); InvalidateRect(hwnd,nullptr,FALSE);}
            }
            EndPaint(hwnd,&ps);
            return 0;
        }
        case WM_DESTROY: PostQuitMessage(0); return 0;
        }
        return DefWindowProcW(hwnd,msg,key,param);
    }
};
static LRESULT CALLBACK dispatch(HWND window,UINT msg,WPARAM key,LPARAM param) {
    auto host=(QueueHost*)GetWindowLongPtrW(window,GWLP_USERDATA);
    if(msg==WM_NCCREATE) {
        host=(QueueHost*)((CREATESTRUCTW*)param)->lpCreateParams;
        SetWindowLongPtrW(window,GWLP_USERDATA,(LONG_PTR)host);
        host->hwnd=window;
    }
    return host?host->onMessage(msg,key,param):DefWindowProcW(window,msg,key,param);
}
int WINAPI WinMain(HINSTANCE instance,HINSTANCE,LPSTR,int show) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    QueueHost host;
    if(!host.init()) return 1;
    WNDCLASSW cls={};
    cls.hInstance=instance;
    cls.lpfnWndProc=dispatch;
    cls.lpszClassName=L"QueueDemo";
    cls.hCursor=LoadCursor(nullptr,IDC_ARROW);
    if(!RegisterClassW(&cls)) return 2;
    host.scale=GetDpiForSystem()/96.f;
    HWND win=CreateWindowW(cls.lpszClassName,L"Queue - UI study",WS_OVERLAPPEDWINDOW,
                  CW_USEDEFAULT,CW_USEDEFAULT,int(656*host.scale),int(700*host.scale),nullptr,nullptr,instance,&host);
    if(!win) return 3;
    ShowWindow(win,show);
    MSG msg;
    while(GetMessageW(&msg,nullptr,0,0)>0) {TranslateMessage(&msg); DispatchMessageW(&msg);}
    return 0;
}
