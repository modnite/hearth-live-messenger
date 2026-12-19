using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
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
            var limit = Ui.Text("set by the server");
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                var mb = s.Limits == null ? null : s.Limits["uploadMb"] ?? s.Limits["maxUploadMb"] ?? s.Limits["fileMb"];
                limit.Text = mb == null ? "set by the server" : mb + " MB per message (server limit)";
            });
            host.Children.Add(Group("Sending files",
                Row("Largest file", limit),
                Check("Send photos in full size", _settings.FullSizePhotos, v => _settings.FullSizePhotos = v, DeviceTag),
                Check("Ask before opening a downloaded file", _settings.AskBeforeOpen, v => _settings.AskBeforeOpen = v, DeviceTag),
                Row("Save downloads to", folder, Btn("Browse…", async () =>
                {
                    var picked = await PickFolderAsync("Where should downloaded files go?");
                    if (picked != null) folder.Text = picked;
                }), Tag(DeviceTag, false))));

            var backup = AppServices.Backup;
            if (backup == null) return;
            host.Children.Add(BackupGroup(backup));
            host.Children.Add(EncryptionGroup());
        }

        internal static string DefaultDownloads()
        {
            var xdg = Environment.GetEnvironmentVariable("XDG_DOWNLOAD_DIR");
            if (!string.IsNullOrWhiteSpace(xdg)) return xdg;
            return System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
        }

        private Control BackupGroup(BackupService backup)
        {
            var settings = backup.Settings;
            var places = new StackPanel();
            var quota = new StackPanel();
            var progress = new TextBlock { Foreground = Ui.Brush("#355A88"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 4) };
            Action<BackupActivity> onActivity = a => Dispatcher.UIThread.Post(() => progress.Text = a == null ? "" : a.Text);
            backup.Activity += onActivity;
            Closed += (s, e) => backup.Activity -= onActivity;

            Action fill = null;
            fill = () => FillPlaces(backup, places, quota, fill);

            var schedule = Combo(110, "Off", "Daily", "Weekly", "Monthly");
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
                Row(null, Btn("Add a place…", async () => { var d = await AskForPlaceAsync(); if (d != null) { settings.AddDestination(d); fill(); } }),
                    Btn("Back up now", () => BackUpNow(backup, fill)),
                    Btn("Restore…", () => RestoreFlow(backup))),
                progress,
                Row("Automatic backup", auto, Tag(DeviceTag, false)),
                Check("Include chat history", settings.IncludeHistory, v => settings.IncludeHistory = v),
                Check("Include pictures and files up to 64 MB", settings.IncludeMedia, v => settings.IncludeMedia = v),
                Row("Keep the last", keep, new TextBlock { Text = "backups in each place", VerticalAlignment = VerticalAlignment.Center }),
                Row(null, Btn("Show backup key…", () => Run(async () =>
                {
                    var key = await backup.KeyAsync();
                    await Prompt.ShowAsync(this, "Your backup key", null, new Prompt.Item("Key (" + key.Id + ")", key.Text, false, true));
                })), Ui.Text("Seals every backup, AES-256-GCM", "#777777")));
            fill();
            return group;
        }

        private void FillPlaces(BackupService backup, StackPanel places, StackPanel quota, Action refresh)
        {
            places.Children.Clear();
            quota.Children.Clear();
            foreach (var d in backup.Settings.Destinations)
            {
                var dest = d;
                BackupRun run;
                backup.Settings.LastRuns.TryGetValue(dest.Id, out run);
                var when = run == null ? "never backed up" : (run.Ok ? "" : "failed: ") + (run.Message ?? "") + (run.At > 0 ? " · " + DateTimeOffset.FromUnixTimeMilliseconds(run.At).LocalDateTime.ToString("d MMM HH:mm") : "");
                var line = Row(null,
                    new TextBlock { Text = KindName(dest.Kind) + " · " + dest.Label, Width = 220, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center, FontWeight = FontWeight.SemiBold },
                    new TextBlock { Text = when, Width = 200, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Ui.Brush(run != null && !run.Ok ? "#C03535" : "#777777"), VerticalAlignment = VerticalAlignment.Center },
                    Btn("Remove", () => { backup.Settings.RemoveDestination(dest.Id); refresh(); }));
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
                var used = new Border { Height = 8, CornerRadius = new CornerRadius(4), Background = Ui.Brush("#2F93C4"), HorizontalAlignment = HorizontalAlignment.Left, Width = 0 };
                var track = new Grid { Height = 8, Margin = new Thickness(0, 4, 0, 6) };
                track.Children.Add(new Border { Background = Ui.Brush("#CFE3EF"), CornerRadius = new CornerRadius(4) });
                track.Children.Add(used);
                track.SizeChanged += (s, e) => used.Width = Math.Min(track.Bounds.Width, track.Bounds.Width * q.Used / q.Limit);
                quota.Children.Add(new TextBlock { Text = "Hearth server: " + (q.Limit / 1048576) + " MB quota · " + (q.Used / 1048576) + " MB used", Foreground = Ui.Brush("#355A88") });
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

        private async Task<Destination> AskForPlaceAsync()
        {
            var window = Ui.NewWindow("Add a place to back up to", 460, 100);
            window.SizeToContent = SizeToContent.Height;
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock { Text = "Add a place", FontSize = 18, Foreground = Ui.Brush("#355A88"), Margin = new Thickness(0, 0, 0, 8) });
            var kinds = new[]
            {
                Tuple.Create(Destination.KindServer, "Hearth server (your own folder there)"), Tuple.Create(Destination.KindFolder, "Folder (this PC, a USB drive or a network share)"),
                Tuple.Create(Destination.KindDav, "WebDAV or Nextcloud"), Tuple.Create(Destination.KindS3, "S3 (MinIO, Backblaze B2, Wasabi, R2, Amazon…)"),
                Tuple.Create(Destination.KindFtp, "FTP or FTPS"), Tuple.Create(Destination.KindSftp, "SFTP (SSH)"),
            };
            var kind = Combo(428, kinds.Select(k => k.Item2).ToArray());
            kind.HorizontalAlignment = HorizontalAlignment.Stretch; kind.Width = double.NaN;
            kind.Margin = new Thickness(0, 0, 0, 8);
            kind.SelectedIndex = 0;
            panel.Children.Add(kind);
            var fields = new StackPanel();
            panel.Children.Add(fields);
            Func<TextBox> box = () => { var b = new TextBox { Height = 24 }; b.Classes.Add("wlm"); return b; };
            var label = box(); var address = box(); var user = box(); var pass = box(); pass.PasswordChar = '•';
            var region = box(); region.Text = "us-east-1"; var bucket = box(); var sub = box();
            Action layout = () =>
            {
                fields.Children.Clear();
                var k = kinds[Math.Max(0, kind.SelectedIndex)].Item1;
                Action<string, Control> add = (t, c) => { fields.Children.Add(new TextBlock { Text = t, Margin = new Thickness(0, 4, 0, 2) }); fields.Children.Add(c); };
                add("Name", label);
                if (k == Destination.KindFolder)
                {
                    add("Folder", address);
                    var browse = Btn("Browse…", async () => { var d = await PickFolderAsync("Backup folder"); if (d != null) address.Text = d; });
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
            };
            kind.SelectionChanged += (s, e) => layout();
            layout();
            var ok = Dialogs.NewButton("Add", 72, isDefault: true); ok.Margin = new Thickness(0, 0, 8, 0);
            var cancel = Dialogs.NewButton("Cancel", 72, isCancel: true);
            var accepted = false;
            ok.Click += (s, e) => { accepted = true; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            panel.Children.Add(new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 14, 0, 0), Children = { ok, cancel } });
            window.Content = panel;
            await window.ShowDialog(this);
            if (!accepted) return null;
            var chosen = kinds[Math.Max(0, kind.SelectedIndex)].Item1;
            var d2 = new Destination
            {
                Kind = chosen, Label = string.IsNullOrWhiteSpace(label.Text) ? KindName(chosen) : label.Text.Trim(),
                Uri = (address.Text ?? "").Trim(), User = user.Text, Pass = pass.Text,
                Extra = chosen == Destination.KindS3 ? (region.Text ?? "").Trim() + "|" + (bucket.Text ?? "").Trim() + "|" + (sub.Text ?? "").Trim() : null,
            };
            if (chosen != Destination.KindServer && d2.Uri.Length == 0) { _statusText.Foreground = Ui.Brush("#C03535"); _statusText.Text = "Give the address or folder."; return null; }
            return d2;
        }

        // ------------------------------------------------------------------ restore

        private void RestoreFlow(BackupService backup)
        {
            var places = backup.Settings.Destinations;
            if (places.Count == 0) { _statusText.Foreground = Ui.Brush("#C03535"); _statusText.Text = "Add a place first."; return; }
            Run(async () =>
            {
                Destination place = places[0];
                if (places.Count > 1)
                {
                    var names = string.Join(", ", places.Select((p, i) => (i + 1) + " = " + p.Label));
                    var pick = await Prompt.ShowAsync(this, "Restore from where?", "Type the number of the place: " + names, new Prompt.Item("Place", "1"));
                    int n;
                    if (pick == null || !int.TryParse(pick[0], out n) || n < 1 || n > places.Count) return;
                    place = places[n - 1];
                }
                var found = await backup.BackupsInAsync(place);
                if (found.Count == 0) throw new InvalidOperationException("There are no backups in " + place.Label + " yet.");
                var lines = string.Join("\n", found.Take(8).Select((e, i) => (i + 1) + " = " + e.Name + " (" + DateTimeOffset.FromUnixTimeMilliseconds(e.Modified).LocalDateTime.ToString("d MMM yyyy HH:mm") + ")"));
                var chosen = await Prompt.ShowAsync(this, "Restore a backup", "Which backup? Type its number.\n" + lines, new Prompt.Item("Backup", "1"));
                int idx;
                if (chosen == null || !int.TryParse(chosen[0], out idx) || idx < 1 || idx > found.Count) return;
                string password = null;
                while (true)
                {
                    try
                    {
                        var message = await backup.RestoreFromAsync(place, found[idx - 1].Name, null, password);
                        _statusText.Foreground = Ui.Brush("#1F7A3A"); _statusText.Text = message;
                        return;
                    }
                    catch (BackupException e) when (e.NeedsPassword || e.NeedsPassphrase)
                    {
                        var ask = await Prompt.ShowAsync(this, e.NeedsPassword ? "Account password" : "Passphrase", e.Message, new Prompt.Item(e.NeedsPassword ? "Account password" : "Passphrase", "", true));
                        if (ask == null) return;
                        password = ask[0];
                        if (e.NeedsPassphrase)
                        {
                            var message = await backup.RestoreFromAsync(place, found[idx - 1].Name, password, null);
                            _statusText.Foreground = Ui.Brush("#1F7A3A"); _statusText.Text = message;
                            return;
                        }
                    }
                }
            });
        }
    }
}
