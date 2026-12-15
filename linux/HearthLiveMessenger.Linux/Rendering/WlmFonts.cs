using Avalonia.Media;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// The client's face is Segoe UI. Linux rarely has it, so the build ships
    /// Selawik, Microsoft's open, metric-compatible stand-in: same advances and
    /// line height, which keeps every pixel-placed label inside its art.
    /// </summary>
    public static class WlmFonts
    {
        public const string FamilyName =
            "Segoe UI, avares://hearth-live-messenger/Assets/fonts#Selawik, Noto Sans, DejaVu Sans";

        public static readonly FontFamily Family = new FontFamily(FamilyName);
    }
}
