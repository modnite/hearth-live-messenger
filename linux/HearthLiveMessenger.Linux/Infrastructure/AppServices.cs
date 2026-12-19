using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>The few things every window shares once someone is signed in.</summary>
    internal static class AppServices
    {
        /// <summary>Backups: where they go, the schedule and the running state. Null before sign-in.</summary>
        public static BackupService Backup { get; set; }
    }
}
