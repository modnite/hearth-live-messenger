using System;
using System.Threading;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// One process per user session, like the client. The second process signals a
    /// named auto-reset event and exits; the first one owns a listener thread that
    /// marshals the request back to the UI thread to restore the window.
    /// </summary>
    internal sealed class SingleInstance : IDisposable
    {
        // HLM_INSTANCE lets a capture or test run live beside the copy that is in use.
        private static readonly string Suffix = Environment.GetEnvironmentVariable("HLM_INSTANCE") ?? string.Empty;
        private static readonly string MutexName = @"Local\HearthLiveMessenger.SingleInstance" + Suffix;
        private static readonly string ActivateEventName = @"Local\HearthLiveMessenger.Activate" + Suffix;

        private readonly Mutex _mutex;
        private EventWaitHandle _activateEvent;
        private Thread _listener;
        private volatile bool _stopping;

        public SingleInstance()
        {
            _mutex = new Mutex(initiallyOwned: true, name: MutexName, createdNew: out var createdNew);
            IsFirstInstance = createdNew;

            if (createdNew)
            {
                _activateEvent = new EventWaitHandle(false, EventResetMode.AutoReset, ActivateEventName);
                _listener = new Thread(Listen) { IsBackground = true, Name = "SingleInstance" };
                _listener.Start();
            }
        }

        public bool IsFirstInstance { get; }

        /// <summary>Raised on the UI thread when another process asks to be shown.</summary>
        public event Action ActivationRequested;

        /// <summary>Called by the second process: asks the running one to come forward.</summary>
        public static void SignalRunningInstance()
        {
            try
            {
                if (EventWaitHandle.TryOpenExisting(ActivateEventName, out var handle))
                {
                    using (handle) { handle.Set(); }
                }
            }
            catch (Exception)
            {
                // The first instance may be starting up or tearing down; nothing to do.
            }
        }

        private void Listen()
        {
            while (!_stopping)
            {
                try
                {
                    if (!_activateEvent.WaitOne(TimeSpan.FromMilliseconds(250))) continue;
                }
                catch (ObjectDisposedException) { return; }

                if (_stopping) return;

                var target = System.Windows.Application.Current?.Dispatcher;
                if (target != null && !target.HasShutdownStarted)
                {
                    target.BeginInvoke(new Action(() => ActivationRequested?.Invoke()));
                }
            }
        }

        public void Dispose()
        {
            _stopping = true;
            _listener?.Join(TimeSpan.FromMilliseconds(500));
            _activateEvent?.Dispose();
            _activateEvent = null;
            try { _mutex.ReleaseMutex(); } catch (ApplicationException) { }
            _mutex.Dispose();
        }
    }
}
