using System;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// What the phone pages need from the operating system. Android fills these in
    /// (Android/AndroidPlatform.cs); the desktop preview harness leaves stubs, so
    /// the same pages can be laid out and screenshotted off the phone.
    /// </summary>
    public static class Platform
    {
        /// <summary>Diagnostics: comma-separated switches from the launch intent (hlm.bisect).</summary>
        public static string Bisect = "";

        public static bool Has(string flag) => ("," + Bisect + ",").Contains("," + flag + ",");

        /// <summary>Folder for settings, the saved sign-in and the error log.</summary>
        public static string DataRoot = System.IO.Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HearthLiveMessenger");

        /// <summary>Seals a secret with the platform key store (Android Keystore); null leaves it in the app-private file.</summary>
        public static Func<string, string> SealSecret = secret => null;

        /// <summary>Opens a secret sealed by SealSecret.</summary>
        public static Func<string, string> OpenSecret = sealedSecret => sealedSecret;

        /// <summary>Opens a link in the phone's browser.</summary>
        public static Action<string> OpenUrl = url => { };

        /// <summary>Plays one of the client's sounds by its base name ("nudge").</summary>
        public static Action<string> PlaySound = name => { };

        /// <summary>A short buzz, for a nudge.</summary>
        public static Action Vibrate = () => { };

        /// <summary>
        /// A message notification while the app is in the background: title, text,
        /// a key that groups notifications from one sender, and what a tap does.
        /// </summary>
        public static Action<string, string, string, Action> NotifyMessage = (title, text, key, tap) => { };

        /// <summary>Clears the message notifications (the app came to the front).</summary>
        public static Action ClearMessageNotifications = () => { };

        /// <summary>Signed in or out: keeps the connection alive in the background while signed in.</summary>
        public static Action<bool> SignedInChanged = signedIn => { };

        /// <summary>An incoming call while the app is in the background: caller, call title, answer, decline.</summary>
        public static Action<string, string, string, Action, Action> NotifyIncomingCall = (roomId, caller, title, answer, decline) => { };

        /// <summary>The ringing is over (answered elsewhere, declined, ended).</summary>
        public static Action<string> CancelIncomingCall = roomId => { };

        /// <summary>A call is live: show the ongoing-call notification and keep the microphone.</summary>
        public static Action<string, bool> CallActiveChanged = (title, active) => { };

        /// <summary>Asks for the microphone and camera before a call; true when the microphone may be used.</summary>
        public static Func<bool, System.Threading.Tasks.Task<bool>> RequestCallPermissions = camera => System.Threading.Tasks.Task.FromResult(true);

        /// <summary>Routes call audio to the loudspeaker (true) or the earpiece/headset (false).</summary>
        public static Action<bool> SetSpeakerphone = on => { };

        /// <summary>A short name for this phone, sent with the call token request.</summary>
        public static string DeviceName = "phone";

        /// <summary>Creates the call surface (Android WebView); null where there is none.</summary>
        public static Func<ICallSurface> CreateCallSurface = () => null;

        /// <summary>True only for a plain-http Hearth server (a local test server): its LiveKit is ws://,
        /// which the https call page may then reach. Never set for an https server.</summary>
        public static bool CallServerInsecure;

        /// <summary>
        /// Creates a native text field (Android EditText) for a NativeTextBox; null where there
        /// is none, and the field stays an ordinary Avalonia TextBox (the desktop preview).
        /// </summary>
        public static Func<NativeFieldKind, INativeTextField> CreateTextField = kind => null;

        /// <summary>How much of the app, in device pixels, the on-screen keyboard covers.</summary>
        public static event Action<double> KeyboardOverlapChanged;

        public static void RaiseKeyboardOverlap(double pixels) => KeyboardOverlapChanged?.Invoke(pixels);

        /// <summary>
        /// Dark (true) or light (false) icons in the status bar and the navigation bar, to suit
        /// the colour of the page drawn behind them.
        /// </summary>
        public static Action<bool, bool> SetSystemBarIcons = (status, navigation) => { };

        /// <summary>Called once the shell has asked for edge-to-edge drawing.</summary>
        public static Action EdgeToEdgeApplied = () => { };
    }

    /// <summary>What a field is for: picks its keyboard, autocorrect and autofill.</summary>
    public enum NativeFieldKind { Text, Username, Password, Name, Message, Search }

    /// <summary>A platform text field laid over a NativeTextBox.</summary>
    public interface INativeTextField
    {
        string Text { get; set; }
        int SelectionStart { get; }
        int SelectionEnd { get; }
        void Select(int start, int end);
        bool Enabled { set; }
        bool HasFocus { get; }

        /// <summary>The grey hint shown while the field is empty (its colour as #RRGGBB, italic or not).</summary>
        void SetHint(string text, string color, bool italic);

        /// <summary>The user changed the text.</summary>
        event Action TextEdited;

        /// <summary>The keyboard's action key (Send, Done, Go).</summary>
        event Action Submitted;

        /// <summary>The keyboard's Next key.</summary>
        event Action NextRequested;

        event Action<bool> FocusChanged;

        /// <summary>
        /// Shows the field at a rectangle in device pixels of the app's view, clipped to another
        /// (the visible part of its scroller), with the text size and left inset in pixels.
        /// </summary>
        void Place(Avalonia.Rect field, Avalonia.Rect clip, double fontPixels, double insetPixels);

        /// <summary>Hides the field (its page is covered or gone).</summary>
        void Hide();

        /// <summary>Gives the field the input focus, with the keyboard.</summary>
        void Focus();

        void Dispose();
    }

    /// <summary>The page that carries a call's audio and video: the shared LiveKit call page.</summary>
    public interface ICallSurface
    {
        /// <summary>The native control to place in the call page's layout.</summary>
        Avalonia.Controls.Control View { get; }

        /// <summary>Messages the page posts to its host (JSON text), as on Windows.</summary>
        event Action<string> MessageReceived;

        /// <summary>Loads the call page.</summary>
        void Load();

        /// <summary>Sends one JSON message to the page.</summary>
        void Post(string json);

        void Dispose();
    }
}
