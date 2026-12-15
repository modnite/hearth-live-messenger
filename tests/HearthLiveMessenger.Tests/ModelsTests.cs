using System;
using System.Collections.Generic;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    /// <summary>
    /// Fixtures are copied from the live contract shapes in server/src/db.ts and routes.ts.
    /// If a field name changes these tests fail before the UI does.
    /// </summary>
    [TestClass]
    public class ModelsTests
    {
        internal const string UserJson = @"{
            ""id"": ""8TavXOjQiUqk8mcZU8aAI"",
            ""username"": ""b"",
            ""displayName"": ""B"",
            ""avatarColor"": ""#ffa94d"",
            ""avatar"": null,
            ""wallpaper"": null,
            ""status"": ""online"",
            ""statusMessage"": ""building a messenger""
        }";

        internal const string MessageJson = @"{
            ""id"": ""msg_1"",
            ""roomId"": ""room_1"",
            ""userId"": ""8TavXOjQiUqk8mcZU8aAI"",
            ""body"": ""hello"",
            ""createdAt"": 1730000000123,
            ""editedAt"": null,
            ""deletedAt"": null,
            ""replyTo"": { ""id"": ""msg_0"", ""userId"": ""u2"", ""body"": ""earlier"", ""deleted"": false },
            ""forwarded"": false,
            ""attachments"": [
              { ""id"": ""att_1"", ""filename"": ""a.png"", ""mime"": ""image/png"", ""size"": 1234,
                ""width"": 640, ""height"": 480, ""encrypted"": 0, ""envelope"": """" }
            ],
            ""reactions"": [ { ""user_id"": ""u2"", ""emoji"": ""👍"" } ],
            ""user"": " + UserJson + @"
        }";

        internal const string RoomJson = @"{
            ""id"": ""room_1"",
            ""kind"": ""group"",
            ""name"": ""somewhere"",
            ""topic"": ""the topic"",
            ""avatar"": null,
            ""encrypted"": false,
            ""createdAt"": 1729000000000,
            ""createdBy"": null,
            ""members"": [ " + UserJson + @" ],
            ""lastMessage"": " + MessageJson + @",
            ""unread"": 3,
            ""archived"": false,
            ""reads"": [ { ""userId"": ""8TavXOjQiUqk8mcZU8aAI"", ""lastReadAt"": 1730000000999 } ],
            ""pinned"": []
        }";

        [TestMethod]
        public void PublicUser_DeserializesEveryField()
        {
            var user = HearthJson.Read<HearthUser>(UserJson);

            Assert.AreEqual("8TavXOjQiUqk8mcZU8aAI", user.Id);
            Assert.AreEqual("b", user.Username);
            Assert.AreEqual("B", user.DisplayName);
            Assert.AreEqual("#ffa94d", user.AvatarColor);
            Assert.IsNull(user.Avatar);
            Assert.IsNull(user.Wallpaper);
            Assert.AreEqual(PresenceStatus.Online, user.Status);
            Assert.AreEqual("building a messenger", user.StatusMessage);
            Assert.IsTrue(user.IsOnline);
        }

        [TestMethod]
        public void Message_KeepsMillisecondTimestampAndNestedShapes()
        {
            var message = HearthJson.Read<Message>(MessageJson);

            Assert.AreEqual(1730000000123L, message.CreatedAt, "timestamps must stay Unix ms, not become DateTime");
            Assert.IsNull(message.EditedAt);
            Assert.IsFalse(message.IsEdited);
            Assert.IsFalse(message.Forwarded);

            Assert.IsNotNull(message.ReplyTo);
            Assert.AreEqual("msg_0", message.ReplyTo.Id);
            Assert.AreEqual("earlier", message.ReplyTo.Body);

            Assert.AreEqual(1, message.Attachments.Count);
            var attachment = message.Attachments[0];
            Assert.AreEqual("a.png", attachment.Filename);
            Assert.AreEqual(1234L, attachment.Size);
            Assert.AreEqual(640, attachment.Width);
            Assert.AreEqual(0, attachment.Encrypted, "attachment.encrypted is numeric on the wire");
            Assert.IsFalse(attachment.IsEncrypted);
            Assert.IsTrue(attachment.IsImage);

            Assert.AreEqual(1, message.Reactions.Count);
            Assert.AreEqual("u2", message.Reactions[0].UserId, "reactions use snake_case user_id");
            Assert.AreEqual("👍", message.Reactions[0].Emoji);

            Assert.IsNotNull(message.User);
            Assert.AreEqual("B", message.User.DisplayName);
        }

        [TestMethod]
        public void Room_DeserializesMembersReadsAndArchivedFlag()
        {
            var room = HearthJson.Read<Room>(RoomJson);

            Assert.AreEqual("room_1", room.Id);
            Assert.IsFalse(room.IsDirect);
            Assert.AreEqual("somewhere", room.Name);
            Assert.AreEqual("the topic", room.Topic);
            Assert.IsFalse(room.Encrypted);
            Assert.AreEqual(1, room.Members.Count);
            Assert.AreEqual(3, room.Unread);
            Assert.IsFalse(room.Archived);
            Assert.AreEqual(1, room.Reads.Count);
            Assert.AreEqual(1730000000999L, room.Reads[0].LastReadAt);
            Assert.IsNotNull(room.Pinned);
            Assert.IsNotNull(room.LastMessage);
        }

        [TestMethod]
        public void DirectMessage_UsesTheOtherMemberAsTitle()
        {
            var room = HearthJson.Read<Room>(RoomJson);
            room.Kind = "dm";
            room.Name = "";
            room.Members[0].Id = "me";
            room.Members[0].DisplayName = "Me";
            room.Members.Add(new RoomMember { Id = "them", Username = "ann", DisplayName = "Ann" });

            Assert.IsTrue(room.IsDirect);
            Assert.AreEqual("Ann", room.Title("me"));
            Assert.AreEqual("them", room.OtherMember("me").Id);
        }

        [TestMethod]
        public void DirectMessage_FallsBackToUsernameWhenDisplayNameEmpty()
        {
            var room = new Room { Kind = "dm", Name = "", Members = new List<RoomMember>() };
            room.Members.Add(new RoomMember { Id = "me" });
            room.Members.Add(new RoomMember { Id = "them", Username = "ann", DisplayName = "" });

            Assert.AreEqual("ann", room.Title("me"));
        }

        [TestMethod]
        public void LoginEnvelope_UnwrapsUser()
        {
            var env = HearthJson.Read<MeEnvelope>("{ \"user\": " + UserJson + " }");

            Assert.IsNotNull(env.User);
            Assert.AreEqual("b", env.User.Username);
        }

        [TestMethod]
        public void ContactList_DeserializesIdsAndPendingSides()
        {
            var json = @"{
                ""contacts"": [ ""u1"", ""u2"" ],
                ""incoming"": [ " + UserJson + @" ],
                ""outgoing"": []
            }";

            var list = HearthJson.Read<ContactList>(json);

            Assert.AreEqual(2, list.Contacts.Count);
            Assert.AreEqual(1, list.Incoming.Count);
            Assert.AreEqual(0, list.Outgoing.Count);
        }

        [TestMethod]
        public void Lookup_RelationOptionalWhenNotFound()
        {
            var missing = HearthJson.Read<LookupResult>("{ \"user\": null }");
            Assert.IsFalse(missing.Found);
            Assert.IsNull(missing.Relation);

            var found = HearthJson.Read<LookupResult>(
                "{ \"user\": { \"id\": \"u1\", \"username\": \"ann\", \"displayName\": \"Ann\", \"avatarColor\": \"#7c6cff\", \"avatar\": null }, \"relation\": \"contact\" }");
            Assert.IsTrue(found.Found);
            Assert.AreEqual("contact", found.Relation);
        }

        [TestMethod]
        public void ServerInfo_ToleratesMissingFeaturesBlock()
        {
            var live = HearthJson.Read<ServerInfo>("{ \"software\": \"hearth-server\", \"name\": \"Hearth\", \"version\": \"0.1.0\", \"apiVersion\": 1 }");

            Assert.AreEqual(1, live.ApiVersion);
            Assert.IsTrue(live.SupportsApiV1);
            Assert.IsNull(live.Features);
            Assert.IsFalse(live.Feature("calls"));
        }

        [TestMethod]
        public void ServerInfo_ReadsFeatureFlags()
        {
            var info = HearthJson.Read<ServerInfo>(
                "{ \"apiVersion\": 1, \"features\": { \"twoStep\": true, \"calls\": false } }");

            Assert.IsTrue(info.Feature("twoStep"));
            Assert.IsFalse(info.Feature("calls"));
            Assert.IsFalse(info.Feature("push"));
        }

        [TestMethod]
        public void PresenceStatus_RejectsOfflineAsAClientChoice()
        {
            Assert.IsTrue(PresenceStatus.IsSettable("online"));
            Assert.IsTrue(PresenceStatus.IsSettable("away"));
            Assert.IsTrue(PresenceStatus.IsSettable("busy"));
            Assert.IsTrue(PresenceStatus.IsSettable("invisible"));
            Assert.IsFalse(PresenceStatus.IsSettable("offline"));
            Assert.IsFalse(PresenceStatus.IsSettable(null));
        }

        [TestMethod]
        public void MediaItem_CarriesMessageAndAuthorUnlikeNestedAttachment()
        {
            var json = @"{
                ""id"": ""att_9"", ""filename"": ""b.jpg"", ""mime"": ""image/jpeg"", ""size"": 9,
                ""width"": null, ""height"": null, ""encrypted"": 1, ""envelope"": ""env"",
                ""createdAt"": 1730000000000, ""messageId"": ""msg_9"", ""userId"": ""u1""
            }";

            var item = HearthJson.Read<MediaItem>(json);

            Assert.IsTrue(item.IsEncrypted);
            Assert.AreEqual("env", item.Envelope);
            Assert.AreEqual(1730000000000L, item.CreatedAt);
            Assert.AreEqual("msg_9", item.MessageId);
            Assert.AreEqual("u1", item.UserId);
        }

        [TestMethod]
        public void AddedMembers_ReportsSkippedReasons()
        {
            var json = @"{ ""room"": " + RoomJson + @",
                ""added"": [ ""u1"" ],
                ""skipped"": [ { ""id"": ""u2"", ""reason"": ""not one of your contacts"" } ] }";

            var result = HearthJson.Read<AddedMembers>(json);

            Assert.AreEqual(1, result.Added.Count);
            Assert.AreEqual(1, result.Skipped.Count);
            Assert.AreEqual("not one of your contacts", result.Skipped[0].Reason);
        }
    }
}
