using System;
using System.IO;
using System.Text;
using Android.Content;
using Android.Webkit;
using Avalonia.Android;
using Avalonia.Controls;
using Avalonia.Platform;
using HearthLiveMessenger.App.Mobile;
using Java.Interop;

namespace HearthLiveMessenger.App.Droid
{
    /// <summary>
    /// The shared LiveKit call page (Assets/call, the same files the Windows build
    /// loads in WebView2) in Android's WebView. The page is served from the APK
    /// under an https address, so the camera and microphone APIs are allowed, and
    /// gets a stand-in for WebView2's window.chrome.webview.postMessage so call.js
    /// runs unchanged.
    /// </summary>
    internal sealed class WebViewCallSurface : ICallSurface
    {
        private const string Origin = "https://appassets.androidplatform.net";
        private const string PageUrl = Origin + "/call/call.html";

        private const string Bridge =
            "<script>window.chrome=window.chrome||{};window.chrome.webview={postMessage:function(m){" +
            "HearthHost.postMessage(typeof m==='string'?m:JSON.stringify(m));}};</script>";

        private readonly Context _context;
        private WebView _web;
        private readonly Host _host;

        public WebViewCallSurface(Context context)
        {
            _context = context;
            _web = new WebView(context);
            _web.SetBackgroundColor(Android.Graphics.Color.ParseColor("#0D1A24"));
            var settings = _web.Settings;
            settings.JavaScriptEnabled = true;
            settings.DomStorageEnabled = true;
            settings.MediaPlaybackRequiresUserGesture = false;
            settings.AllowFileAccess = false;
            settings.AllowContentAccess = false;
            // A local test server speaks plain http, so its LiveKit is ws://: let only that case through.
            if (Platform.CallServerInsecure) settings.MixedContentMode = MixedContentHandling.AlwaysAllow;
            _web.SetWebViewClient(new Client(this));
            _web.SetWebChromeClient(new Chrome());
            _web.AddJavascriptInterface(new JsBridge(this), "HearthHost");
            _host = new Host(_web);
        }

        public Control View => _host;

        public event Action<string> MessageReceived;

        public void Load() => _web?.LoadUrl(PageUrl);

        public void Post(string script)
        {
            // The runnable can run after hang-up, once the WebView's managed peer is gone
            // (ObjectDisposedException in EvaluateJavascript crashed the app at every End).
            var web = _web;
            if (!Alive(web)) return;
            try
            {
                web.Post(() =>
                {
                    if (_web != web || !Alive(web)) return;
                    try { web.EvaluateJavascript(script, null); }
                    catch (ObjectDisposedException) { }
                });
            }
            catch (ObjectDisposedException) { }
        }

        private static bool Alive(WebView web) => web != null && web.Handle != IntPtr.Zero;

        public void Dispose()
        {
            var web = _web;
            _web = null;
            if (!Alive(web)) return;
            try
            {
                web.LoadUrl("about:blank");
                web.RemoveJavascriptInterface("HearthHost");
                web.Destroy();
            }
            catch (Exception) { }
        }

        private void Raise(string json) => MessageReceived?.Invoke(json);

        private WebResourceResponse Serve(string path)
        {
            if (!path.StartsWith("/call/", StringComparison.Ordinal)) return null;
            var name = path.Substring("/call/".Length);
            if (name.Contains("..") || name.Contains("/")) return null;
            try
            {
                var stream = _context.Assets.Open("call/" + name);
                string mime = name.EndsWith(".html", StringComparison.Ordinal) ? "text/html"
                    : name.EndsWith(".js", StringComparison.Ordinal) ? "application/javascript" : "application/octet-stream";
                if (mime == "text/html")
                {
                    string html;
                    using (var reader = new StreamReader(stream)) html = reader.ReadToEnd();
                    html = html.Replace("<head>", "<head>" + Bridge);
                    stream = new MemoryStream(Encoding.UTF8.GetBytes(html));
                }
                return new WebResourceResponse(mime, "utf-8", stream);
            }
            catch (Exception)
            {
                return null;
            }
        }

        private sealed class Client : WebViewClient
        {
            private readonly WebViewCallSurface _owner;
            public Client(WebViewCallSurface owner) { _owner = owner; }

            public override WebResourceResponse ShouldInterceptRequest(WebView view, IWebResourceRequest request)
            {
                var url = request?.Url;
                if (url != null && url.Host == "appassets.androidplatform.net") return _owner.Serve(url.Path ?? string.Empty);
                return base.ShouldInterceptRequest(view, request);
            }

            public override bool ShouldOverrideUrlLoading(WebView view, IWebResourceRequest request) => true;

            public override void OnPageFinished(WebView view, string url)
            {
                base.OnPageFinished(view, url);
                if (url == PageUrl) _owner.Raise("{\"type\":\"ready\"}");
            }
        }

        private sealed class Chrome : WebChromeClient
        {
            // The app already holds the microphone and camera permissions; pass them to the page.
            public override void OnPermissionRequest(PermissionRequest request)
            {
                if (request.Origin != null && request.Origin.ToString().StartsWith(Origin, StringComparison.Ordinal))
                    request.Grant(request.GetResources());
                else
                    request.Deny();
                Android.Util.Log.Info("HLMCALL", "page asked for " + string.Join(",", request.GetResources() ?? new string[0]) + " from " + request.Origin);
            }

            // The page's console (call.js logs every camera and microphone step) goes to logcat, tag HLMCALL.
            public override bool OnConsoleMessage(ConsoleMessage consoleMessage)
            {
                // Chromium's own messages can quote the LiveKit address with its access token: never log the token.
                try
                {
                    var text = System.Text.RegularExpressions.Regex.Replace(consoleMessage.Message() ?? string.Empty, "access_token=[^&'\\s]+", "access_token=<redacted>");
                    Android.Util.Log.Info("HLMCALL", text + " (" + consoleMessage.InvokeMessageLevel() + ")");
                }
                catch (Exception) { }
                return true;
            }
        }

        private sealed class JsBridge : Java.Lang.Object
        {
            private readonly WebViewCallSurface _owner;
            public JsBridge(WebViewCallSurface owner) { _owner = owner; }

            [JavascriptInterface]
            [Export("postMessage")]
            public void PostMessage(string json) => _owner.Raise(json);
        }

        /// <summary>Places the WebView in the Avalonia layout.</summary>
        private sealed class Host : NativeControlHost
        {
            private readonly WebView _web;
            public Host(WebView web) { _web = web; }

            protected override IPlatformHandle CreateNativeControlCore(IPlatformHandle parent)
            {
                return new AndroidViewControlHandle(_web);
            }

            protected override void DestroyNativeControlCore(IPlatformHandle control)
            {
                // The surface owns the WebView and destroys it in Dispose.
            }
        }
    }
}
