using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Options, page six: sending files, and backup with encryption (board G of the desktop design).</summary>
    public partial class OptionsWindow
    {
        private void FilesPage(StackPanel host)
        {
            var folder = Field(_settings.DownloadFolder ?? DefaultDownloads(), 230);
            _apply.Add(() => _settings.DownloadFolder = string.IsNullOrWhiteSpace(folder.Text) ? null : folder.Text.Trim());
            var limit = new TextBlock { Text = "set by the server", VerticalAlignment = VerticalAlignment.Center };
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                var mb = s.Limits == null ? null : s.Limits["uploadMb"] ?? s.Limits["maxUploadMb"] ?? s.Limits["fileMb"];
                limit.Text = mb == null ? "set by the server" : mb + " MB per message (server limit)";
            });
            host.Children.Add(Group("Sending files",
                Row("Largest file", limit),
                Check("Ask before opening a downloaded file", _settings.AskBeforeOpen, v => _settings.AskBeforeOpen = v, DeviceTag),
                Row("Save downloads to", folder, Btn("Browse…", (s, e) =>
                {
                    var dialog = new System.Windows.Forms.FolderBrowserDialog { SelectedPath = folder.Text, Description = "Where should downloaded files go?" };
                    if (dialog.ShowDialog() == System.Windows.Forms.DialogResult.OK) folder.Text = dialog.SelectedPath;
                }), Tag(DeviceTag, false))));

            var backup = AppServices.Backup;
            if (backup == null) { host.Children.Add(Group("Backup and encryption", Note("Backup is not available until you are signed in."))); return; }
            host.Children.Add(BackupGroup(backup));
            host.Children.Add(EncryptionGroup());
        }

        private static string DefaultDownloads()
        {
            return System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
        }

        private UIElement BackupGroup(BackupService backup)
        {
            var settings = backup.Settings;
            var places = new StackPanel();
            var quota = new StackPanel();
            var progress = new TextBlock { Foreground = Brush("#355A88"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 4) };
            Action<BackupActivity> onActivity = a => Dispatcher.BeginInvoke(new Action(() => progress.Text = a == null ? "" : a.Text));
            backup.Activity += onActivity;
            Closed += (s, e) => backup.Activity -= onActivity;

            Action fill = null;
            fill = () => FillPlaces(backup, places, quota, fill);

            var schedule = new ComboBox { Width = 110, Height = 22 };
            foreach (var n in new[] { "Off", "Daily", "Weekly", "Monthly" }) schedule.Items.Add(n);
            schedule.SelectedIndex = (int)settings.Schedule;
            var time = Field(string.Format("{0:00}:{1:00}", settings.AtMinute / 60, settings.AtMinute % 60), 54);
            var keep = Field(settings.Keep.ToString(), 40);
            var auto = new StackPanel { Orientation = Orientation.Horizontal };
            auto.Children.Add(schedule);
            auto.Children.Add(new TextBlock { Text = "  at ", VerticalAlignment = VerticalAlignment.Center });
            auto.Children.Add(time);
            _apply.Add(() =>
            {
                settings.Schedule = (BackupSchedule)Math.Max(0, schedule.SelectedIndex);
                var parts = (time.Text ?? "").Split(':');
                int h, m;
                if (parts.Length == 2 && int.TryParse(parts[0], out h) && int.TryParse(parts[1], out m)) settings.AtMinute = h * 60 + m;
                int k; if (int.TryParse(keep.Text, out k)) settings.Keep = k;
            });

            var group = Group("Backup and encryption",
                quota, places,
                Row(null, Btn("Add a place…", (s, e) => { var d = AskForPlace(); if (d != null) { settings.AddDestination(d); fill(); } }),
                    Btn("Back up now", (s, e) => BackUpNow(backup, fill)),
                    Btn("Restore…", (s, e) => RestoreFlow(backup))),
                progress,
                Row("Automatic backup", auto, Tag(DeviceTag, false)),
                Check("Include chat history", settings.IncludeHistory, v => settings.IncludeHistory = v),
                Check("Include pictures and files up to 64 MB", settings.IncludeMedia, v => settings.IncludeMedia = v),
                Row("Keep the last", keep, new TextBlock { Text = "backups in each place", VerticalAlignment = VerticalAlignment.Center }),
                Row(null, Btn("Show backup key…", (s, e) => Run(async () =>
                {
                    var key = await backup.KeyAsync();
                    Prompt.Show(this, "Your backup key", "This key seals every backup of this account (AES-256-GCM). Keep a copy somewhere safe: with it, a backup can be opened without signing in.", new Prompt.Item("Key (" + key.Id + ")", key.Text, false, true));
                })), new TextBlock { Text = "Seals every backup, AES-256-GCM", Foreground = Brush("#777777"), VerticalAlignment = VerticalAlignment.Center }),
                Note("Everything is sealed on this PC before it leaves, so the places you choose cannot read it."));
            fill();
            return group;
        }

        private void FillPlaces(BackupService backup, StackPanel places, StackPanel quota, Action refresh)
        {
            places.Children.Clear();
            quota.Children.Clear();
            var all = backup.Settings.Destinations;
            if (all.Count == 0) places.Children.Add(Note("No place to back up to yet. Add the Hearth server, a folder, WebDAV, S3, FTP or SFTP."));
            foreach (var d in all)
            {
                var dest = d;
                BackupRun run;
                backup.Settings.LastRuns.TryGetValue(dest.Id, out run);
                var when = run == null ? "never backed up" : (run.Ok ? "" : "failed: ") + (run.Message ?? "") + (run.At > 0 ? " · " + DateTimeOffset.FromUnixTimeMilliseconds(run.At).LocalDateTime.ToString("d MMM HH:mm") : "");
                var line = Row(null,
                    new TextBlock { Text = KindName(dest.Kind) + " · " + dest.Label, Width = 220, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center, FontWeight = FontWeights.SemiBold },
                    new TextBlock { Text = when, Width = 200, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Brush(run != null && !run.Ok ? "#C03535" : "#777777"), VerticalAlignment = VerticalAlignment.Center },
                    Btn("Remove", (s, e) => { backup.Settings.RemoveDestination(dest.Id); refresh(); }));
                line.Margin = new Thickness(0, 0, 0, 4);
                places.Children.Add(line);
                if (dest.Kind == Destination.KindServer) ShowQuota(backup, dest, quota);
            }
        }

        private async void ShowQuota(BackupService backup, Destination dest, StackPanel quota)
        {
            try
            {
                var target = (ServerTarget)backup.TargetFor(dest);
                await target.ListAsync(System.Threading.CancellationToken.None);
                var q = target.LastQuota;
                if (q == null || q.Limit <= 0) return;
                var used = new System.Windows.Shapes.Rectangle { Height = 8, RadiusX = 4, RadiusY = 4, Fill = Brush("#2F93C4"), HorizontalAlignment = HorizontalAlignment.Left, Width = 0 };
                var track = new Border { Height = 8, Background = Brush("#CFE3EF"), CornerRadius = new CornerRadius(4), Margin = new Thickness(0, 4, 0, 6), Child = used };
                track.SizeChanged += (s, e) => used.Width = Math.Min(track.ActualWidth, track.ActualWidth * q.Used / q.Limit);
                quota.Children.Add(new TextBlock { Text = "Hearth server: " + (q.Limit / 1048576) + " MB quota · " + (q.Used / 1048576) + " MB used", Foreground = Brush("#355A88") });
                quota.Children.Add(track);
            }
            catch (Exception) { }
        }

        private static string KindName(string kind)
        {
            switch (kind)
            {
                case Destination.KindServer: return "Hearth server";
                case Destination.KindFolder: return "Folder";
                case Destination.KindS3: return "S3";
                case Destination.KindFtp: return "FTP";
                case Destination.KindSftp: return "SFTP";
                default: return "WebDAV";
            }
        }

        private void BackUpNow(BackupService backup, Action refresh)
        {
            Run(async () =>
            {
                var results = await backup.RunNowAsync(true);
                var failed = results.Where(r => !r.Value.Ok).ToList();
                if (failed.Count > 0) throw new InvalidOperationException(failed[0].Key.Label + ": " + failed[0].Value.Message);
            }, "Backed up.", refresh);
        }

        // ------------------------------------------------------------------ add a place

        private Destination AskForPlace()
        {
            var window = new Window
            {
                Title = "Add a place to back up to", Owner = this, WindowStartupLocation = WindowStartupLocation.CenterOwner, SizeToContent = SizeToContent.Height, Width = 460,
                ResizeMode = ResizeMode.NoResize, Background = Brush("#EEF4F8"), FontFamily = new System.Windows.Media.FontFamily("Segoe UI"), FontSize = 12,
            };
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock { Text = "Add a place", FontSize = 18, Foreground = Brush("#355A88"), Margin = new Thickness(0, 0, 0, 8) });
            var kind = new ComboBox { Height = 24, Margin = new Thickness(0, 0, 0, 8) };
            var kinds = new[]
            {
                Tuple.Create(Destination.KindServer, "Hearth server (your own folder there)"), Tuple.Create(Destination.KindFolder, "Folder (this PC, a USB drive or a network share)"),
                Tuple.Create(Destination.KindDav, "WebDAV or Nextcloud"), Tuple.Create(Destination.KindS3, "S3 (MinIO, Backblaze B2, Wasabi, R2, Amazon…)"),
                Tuple.Create(Destination.KindFtp, "FTP or FTPS"), Tuple.Create(Destination.KindSftp, "SFTP (SSH)"),
            };
            foreach (var k in kinds) kind.Items.Add(k.Item2);
            kind.SelectedIndex = 0;
            panel.Children.Add(kind);
            var fields = new StackPanel();
            panel.Children.Add(fields);
            var label = new TextBox { Height = 24 }; var address = new TextBox { Height = 24 }; var user = new TextBox { Height = 24 }; var pass = new PasswordBox { Height = 24 };
            var region = new TextBox { Height = 24, Text = "us-east-1" }; var bucket = new TextBox { Height = 24 }; var sub = new TextBox { Height = 24 };
            Action layout = () =>
            {
                fields.Children.Clear();
                var k = kinds[Math.Max(0, kind.SelectedIndex)].Item1;
                Action<string, Control> add = (t, c) => { fields.Children.Add(new TextBlock { Text = t, Margin = new Thickness(0, 4, 0, 2) }); fields.Children.Add(c); };
                add("Name", label);
                if (k == Destination.KindFolder)
                {
                    add("Folder", address);
                    var browse = Btn("Browse…", (s, e) =>
                    {
                        var d = new System.Windows.Forms.FolderBrowserDialog();
                        if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) address.Text = d.SelectedPath;
                    });
                    browse.HorizontalAlignment = HorizontalAlignment.Left; browse.Margin = new Thickness(0, 4, 0, 0);
                    fields.Children.Add(browse);
                }
                else if (k != Destination.KindServer)
                {
                    add(k == Destination.KindS3 ? "Address (https://s3.example.com)" : k == Destination.KindDav ? "Folder address (https://…/remote.php/dav/files/me/backups)" : k == Destination.KindFtp ? "Address (ftp://host/folder or ftps://host/folder)" : "Address (sftp://host/folder)", address);
                    add(k == Destination.KindS3 ? "Access key" : "User name", user);
                    add(k == Destination.KindS3 ? "Secret" : "Password", pass);
                    if (k == Destination.KindS3) { add("Region", region); add("Bucket", bucket); add("Folder in the bucket (optional)", sub); }
                }
                else fields.Children.Add(new TextBlock { Text = "Backups go to your own folder on the Hearth server you are signed in to. The server cannot read them.", TextWrapping = TextWrapping.Wrap, Foreground = Brush("#777777"), Margin = new Thickness(0, 6, 0, 0) });
            };
            kind.SelectionChanged += (s, e) => layout();
            layout();
            var ok = new Button { Content = "Add", Width = 72, Height = 23, IsDefault = true, Margin = new Thickness(0, 0, 8, 0) };
            var cancel = new Button { Content = "Cancel", Width = 72, Height = 23, IsCancel = true };
            ok.Click += (s, e) => window.DialogResult = true;
            panel.Children.Add(new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 14, 0, 0), Children = { ok, cancel } });
            window.Content = panel;
            if (window.ShowDialog() != true) return null;
            var chosen = kinds[Math.Max(0, kind.SelectedIndex)].Item1;
            var d2 = new Destination
            {
                Kind = chosen, Label = string.IsNullOrWhiteSpace(label.Text) ? KindName(chosen) : label.Text.Trim(),
                Uri = (address.Text ?? "").Trim(), User = user.Text, Pass = pass.Password,
                Extra = chosen == Destination.KindS3 ? region.Text.Trim() + "|" + bucket.Text.Trim() + "|" + sub.Text.Trim() : null,
            };
            if (chosen != Destination.KindServer && d2.Uri.Length == 0) { StatusText.Text = "Give the address or folder."; return null; }
            return d2;
        }

        // ------------------------------------------------------------------ restore

        private void RestoreFlow(BackupService backup)
        {
            var places = backup.Settings.Destinations;
            if (places.Count == 0) { StatusText.Foreground = Brush("#C03535"); StatusText.Text = "Add a place first."; return; }
            Run(async () =>
            {
                Destination place = places[0];
                if (places.Count > 1)
                {
                    var names = string.Join(", ", places.Select((p, i) => (i + 1) + " = " + p.Label));
                    var pick = Prompt.Show(this, "Restore from where?", "Type the number of the place: " + names, new Prompt.Item("Place", "1"));
                    int n;
                    if (pick == null || !int.TryParse(pick[0], out n) || n < 1 || n > places.Count) return;
                    place = places[n - 1];
                }
                var found = await backup.BackupsInAsync(place);
                if (found.Count == 0) throw new InvalidOperationException("There are no backups in " + place.Label + " yet.");
                var lines = string.Join("\n", found.Take(8).Select((e, i) => (i + 1) + " = " + e.Name + " (" + DateTimeOffset.FromUnixTimeMilliseconds(e.Modified).LocalDateTime.ToString("d MMM yyyy HH:mm") + ")"));
                var chosen = Prompt.Show(this, "Restore a backup", "Which backup? Type its number. Restoring puts back your encryption key and your settings.\n" + lines, new Prompt.Item("Backup", "1"));
                int idx;
                if (chosen == null || !int.TryParse(chosen[0], out idx) || idx < 1 || idx > found.Count) return;
                string password = null;
                while (true)
                {
                    try
                    {
                        var message = await backup.RestoreFromAsync(place, found[idx - 1].Name, null, password);
                        StatusText.Foreground = Brush("#1F7A3A"); StatusText.Text = message;
                        return;
                    }
                    catch (BackupException e) when (e.NeedsPassword || e.NeedsPassphrase)
                    {
                        var ask = Prompt.Show(this, e.NeedsPassword ? "Account password" : "Passphrase", e.Message, new Prompt.Item(e.NeedsPassword ? "Account password" : "Passphrase", "", true));
                        if (ask == null) return;
                        password = ask[0];
                        if (e.NeedsPassphrase)
                        {
                            var message = await backup.RestoreFromAsync(place, found[idx - 1].Name, password, null);
                            StatusText.Foreground = Brush("#1F7A3A"); StatusText.Text = message;
                            return;
                        }
                    }
                }
            });
        }
    }
}
