using System;
using System.Diagnostics;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Call media for Windows 10 and later: an embedded Edge (WebView2) surface that
    /// runs the Hearth web client, which has LiveKit/WebRTC. Windows 7 has no
    /// WebView2 runtime, so the caller steers to the browser instead.
    ///
    /// The session cookie is copied into the WebView2 profile, so the web client is
    /// already signed in as the same account.
    /// </summary>
    internal sealed class WebViewCallSurface : IDisposable
    {
        private WebView2 _view;
        private bool _disposed;

        /// <summary>True on Windows 10 or later with the WebView2 runtime installed.</summary>
        public static bool IsSupported
        {
            get
            {
                if (Environment.OSVersion.Version.Major < 10) return false;
                try
                {
                    return !string.IsNullOrEmpty(CoreWebView2Environment.GetAvailableBrowserVersionString());
                }
                catch (Exception)
                {
                    return false;
                }
            }
        }

        public WebView2 View { get { return _view; } }

        public async Task<bool> StartAsync(System.Windows.Controls.ContentControl hostControl,
            string roomUrl, string host, string sessionCookie)
        {
            if (!IsSupported || hostControl == null) return false;

            try
            {
                _view = new WebView2();
                // WebView2 only initialises once it is in a visual tree.
                hostControl.Content = _view;

                var userData = System.IO.Path.Combine(DataPaths.Root, "webview");
                var environment = await CoreWebView2Environment.CreateAsync(null, userData);
                await _view.EnsureCoreWebView2Async(environment);

                if (!string.IsNullOrEmpty(sessionCookie))
                {
                    // Sign the embedded browser in as the same person.
                    var cookies = _view.CoreWebView2.CookieManager;
                    var cookie = cookies.CreateCookie("hearth_session", sessionCookie, host, "/");
                    cookie.IsHttpOnly = true;
                    cookie.IsSecure = true;
                    cookies.AddOrUpdateCookie(cookie);
                }

                _view.Source = new Uri(roomUrl);
                return true;
            }
            catch (Exception ex)
            {
                Debug.WriteLine("webview call surface: " + ex.Message);
                try { hostControl.Content = null; } catch (Exception) { }
                Dispose();
                return false;
            }
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            try { _view?.Dispose(); } catch (Exception) { }
            _view = null;
        }
    }
}
