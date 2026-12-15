using System;
using System.ComponentModel;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input.Platform;
using Avalonia.Platform.Storage;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App
{
    // A phone has one screen, not windows. The shared Linux code is written against
    // Avalonia's Window; inside this namespace "Window" finds this class first, so
    // that code compiles unchanged and each of its windows becomes a page of the
    // PhoneShell: Show pushes it, Activate brings it to the top, Close pops it,
    // ShowDialog lays it over the current page as a sheet.

    public enum WindowCloseReason
    {
        Undefined,
        WindowClosing,
        OwnerWindowClosing,
        ApplicationShutdown,
        OSShutdown,
    }

    public class WindowClosingEventArgs : CancelEventArgs
    {
        public WindowClosingEventArgs(WindowCloseReason reason, bool isProgrammatic)
        {
            CloseReason = reason;
            IsProgrammatic = isProgrammatic;
        }

        public WindowCloseReason CloseReason { get; }
        public bool IsProgrammatic { get; }
    }

    /// <summary>
    /// A shared window that needs phone-only setup implements this in a
    /// "*.Phone.cs" partial class file; the shell calls it as the page opens.
    /// </summary>
    internal interface IPhonePage
    {
        void OnPhoneOpening();
    }

    public class Window : UserControl
    {
        public static readonly StyledProperty<string> TitleProperty =
            AvaloniaProperty.Register<Window, string>(nameof(Title), string.Empty);

        /// <summary>
        /// The width the page's layout was drawn for. The shell scales the page so
        /// this many layout pixels fill the phone's width (0 = no scaling).
        /// </summary>
        public static readonly StyledProperty<double> DesignWidthProperty =
            AvaloniaProperty.Register<Window, double>(nameof(DesignWidth));

        private TaskCompletionSource<object> _dialog;
        private bool _closing;

        public string Title { get => GetValue(TitleProperty); set => SetValue(TitleProperty, value); }
        public double DesignWidth { get => GetValue(DesignWidthProperty); set => SetValue(DesignWidthProperty, value); }

        // Desktop window settings the shared code sets. On a phone they only describe
        // the sheet a dialog is drawn in, so they are kept and never laid out.
        public new double Width { get; set; } = double.NaN;
        public new double Height { get; set; } = double.NaN;
        public new double MinWidth { get; set; }
        public new double MinHeight { get; set; }
        public object Icon { get; set; }
        public bool CanResize { get; set; } = true;
        public bool ShowInTaskbar { get; set; } = true;
        public bool ShowActivated { get; set; } = true;
        public bool Topmost { get; set; }
        public SizeToContent SizeToContent { get; set; }
        public SystemDecorations SystemDecorations { get; set; } = SystemDecorations.Full;
        public WindowStartupLocation WindowStartupLocation { get; set; }
        public WindowState WindowState { get; set; } = WindowState.Normal;

        public event EventHandler Opened;
        public event EventHandler Closed;
        public event EventHandler Activated;
        public event EventHandler Deactivated;
        public event EventHandler<WindowClosingEventArgs> Closing;

        /// <summary>True while this page is the one on screen and the app is in front.</summary>
        public bool IsActive { get; private set; }

        /// <summary>Shown as a sheet over another page rather than as a page of its own.</summary>
        public bool IsDialog { get; private set; }

        internal bool IsShown { get; private set; }

        public IStorageProvider StorageProvider => TopLevel.GetTopLevel(this)?.StorageProvider ?? PhoneShell.Current?.TopLevel?.StorageProvider;
        public IClipboard Clipboard => TopLevel.GetTopLevel(this)?.Clipboard ?? PhoneShell.Current?.TopLevel?.Clipboard;

        public void Show()
        {
            if (IsShown)
            {
                Activate();
                return;
            }
            IsShown = true;
            (this as IPhonePage)?.OnPhoneOpening();
            PhoneShell.Current.Push(this);
            RaiseOpenedWhenLaidOut();
        }

        public void Show(Window owner) => Show();

        public Task ShowDialog(Window owner) => ShowDialog<object>(owner);

        public async Task<TResult> ShowDialog<TResult>(Window owner)
        {
            if (IsShown) return default(TResult);
            IsShown = true;
            IsDialog = true;
            _dialog = new TaskCompletionSource<object>();
            (this as IPhonePage)?.OnPhoneOpening();
            PhoneShell.Current.PushDialog(this);
            RaiseOpenedWhenLaidOut();
            var result = await _dialog.Task;
            return result is TResult typed ? typed : default(TResult);
        }

        public void Activate()
        {
            if (!IsShown) return;
            WindowState = WindowState.Normal;
            PhoneShell.Current.BringToFront(this);
        }

        public void Hide()
        {
            PhoneShell.Current?.SendAppToBack();
        }

        public void Close() => Close(null);

        public void Close(object dialogResult) => CloseCore(WindowCloseReason.WindowClosing, true, dialogResult);

        /// <summary>The phone's Back gesture on this page: like the window's close box.</summary>
        internal bool RequestClose() => CloseCore(WindowCloseReason.WindowClosing, false, null);

        private bool CloseCore(WindowCloseReason reason, bool programmatic, object dialogResult)
        {
            if (!IsShown || _closing) return false;
            var args = new WindowClosingEventArgs(reason, programmatic);
            OnClosing(args);
            if (args.Cancel) return false;

            _closing = true;
            try
            {
                IsShown = false;
                SetActive(false);
                PhoneShell.Current.Remove(this);
                OnClosed(EventArgs.Empty);
                _dialog?.TrySetResult(dialogResult);
                _dialog = null;
            }
            finally
            {
                _closing = false;
            }
            return true;
        }

        internal void SetActive(bool active)
        {
            if (IsActive == active) return;
            IsActive = active;
            if (active) Activated?.Invoke(this, EventArgs.Empty);
            else Deactivated?.Invoke(this, EventArgs.Empty);
        }

        // A desktop window raises Opened once it is on screen and measured; the
        // shared code sizes art and moves focus there, so wait for layout too.
        private void RaiseOpenedWhenLaidOut()
        {
            Avalonia.Threading.Dispatcher.UIThread.Post(() =>
            {
                if (IsShown) OnOpened(EventArgs.Empty);
            }, Avalonia.Threading.DispatcherPriority.Loaded);
        }

        protected virtual void OnOpened(EventArgs e) => Opened?.Invoke(this, e);
        protected virtual void OnClosing(WindowClosingEventArgs e) => Closing?.Invoke(this, e);
        protected virtual void OnClosed(EventArgs e) => Closed?.Invoke(this, e);
    }
}
