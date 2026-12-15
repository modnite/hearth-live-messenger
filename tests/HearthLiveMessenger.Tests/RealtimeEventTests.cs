using System;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class RealtimeEventTests
    {
        [TestMethod]
        public void EveryDocumentedServerFrameMapsToAKind()
        {
            var cases = new[]
            {
                new { Type = "ready", Kind = RealtimeEventKind.Ready },
                new { Type = "presence", Kind = RealtimeEventKind.Presence },
                new { Type = "subscribed", Kind = RealtimeEventKind.Subscribed },
                new { Type = "message", Kind = RealtimeEventKind.Message },
                new { Type = "message.updated", Kind = RealtimeEventKind.MessageUpdated },
                new { Type = "message.deleted", Kind = RealtimeEventKind.MessageDeleted },
                new { Type = "pins", Kind = RealtimeEventKind.Pins },
                new { Type = "read", Kind = RealtimeEventKind.Read },
                new { Type = "typing", Kind = RealtimeEventKind.Typing },
                new { Type = "nudge", Kind = RealtimeEventKind.Nudge },
                new { Type = "room.updated", Kind = RealtimeEventKind.RoomUpdated },
                new { Type = "room.removed", Kind = RealtimeEventKind.RoomRemoved },
                new { Type = "room.event", Kind = RealtimeEventKind.RoomEvent },
                new { Type = "contacts.changed", Kind = RealtimeEventKind.ContactsChanged },
                new { Type = "call.active", Kind = RealtimeEventKind.CallActive },
                new { Type = "call.ring", Kind = RealtimeEventKind.CallRing },
                new { Type = "call.ring.stop", Kind = RealtimeEventKind.CallRingStop },
                new { Type = "call.accepted", Kind = RealtimeEventKind.CallAccepted },
                new { Type = "call.declined", Kind = RealtimeEventKind.CallDeclined },
                new { Type = "call.end", Kind = RealtimeEventKind.CallEnd },
            };

            foreach (var c in cases)
            {
                var ev = RealtimeEvent.Parse("{ \"t\": \"" + c.Type + "\" }");
                Assert.IsNotNull(ev, c.Type);
                Assert.AreEqual(c.Kind, ev.Kind, c.Type);
            }
        }

        [TestMethod]
        public void ReadyCarriesMeOnlineAndCalls()
        {
            var json = @"{ ""t"": ""ready"",
                ""me"": " + ModelsTests.UserJson + @",
                ""online"": [ " + ModelsTests.UserJson + @" ],
                ""calls"": [ { ""roomId"": ""r1"", ""ringing"": true, ""startedBy"": ""u1"",
                               ""startedAt"": 1730000000000, ""participants"": [ ""u1"" ], ""states"": {} } ] }";

            var ev = RealtimeEvent.Parse(json);

            Assert.AreEqual(RealtimeEventKind.Ready, ev.Kind);
            Assert.AreEqual("b", ev.Me.Username);
            Assert.AreEqual(1, ev.Online.Count);
            Assert.AreEqual(1, ev.Calls.Count);
            Assert.IsTrue(ev.Calls[0].Ringing);
        }

        [TestMethod]
        public void MessageFrameUnwrapsFullMessage()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"message\", \"message\": " + ModelsTests.MessageJson + " }");

            Assert.AreEqual(RealtimeEventKind.Message, ev.Kind);
            Assert.IsNotNull(ev.Message);
            Assert.AreEqual("hello", ev.Message.Body);
            Assert.AreEqual("room_1", ev.Message.RoomId);
        }

        [TestMethod]
        public void TypingFrameCarriesFlag()
        {
            var on = RealtimeEvent.Parse("{ \"t\": \"typing\", \"roomId\": \"r1\", \"userId\": \"u2\", \"typing\": true }");
            Assert.AreEqual(true, on.Typing);
            Assert.AreEqual("r1", on.RoomId);
            Assert.AreEqual("u2", on.UserId);

            var off = RealtimeEvent.Parse("{ \"t\": \"typing\", \"roomId\": \"r1\", \"userId\": \"u2\", \"typing\": false }");
            Assert.AreEqual(false, off.Typing);

            var missing = RealtimeEvent.Parse("{ \"t\": \"typing\", \"roomId\": \"r1\" }");
            Assert.IsNull(missing.Typing, "absent flag must not silently read as true");
        }

        [TestMethod]
        public void DeletedFrameHasRoomAndId()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"message.deleted\", \"roomId\": \"r1\", \"id\": \"m1\" }");

            Assert.AreEqual(RealtimeEventKind.MessageDeleted, ev.Kind);
            Assert.AreEqual("r1", ev.RoomId);
            Assert.AreEqual("m1", ev.Id);
        }

        [TestMethod]
        public void ReadFrameCarriesTimestamp()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"read\", \"roomId\": \"r1\", \"userId\": \"u1\", \"at\": 1730000000123 }");

            Assert.AreEqual(1730000000123L, ev.At);
        }

        [TestMethod]
        public void RoomUpdatedUnwrapsRoom()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"room.updated\", \"room\": " + ModelsTests.RoomJson + " }");

            Assert.AreEqual(RealtimeEventKind.RoomUpdated, ev.Kind);
            Assert.IsNotNull(ev.Room);
            Assert.AreEqual("somewhere", ev.Room.Name);
        }

        [TestMethod]
        public void RoomEventCarriesSystemText()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"room.event\", \"roomId\": \"r1\", \"text\": \"Ann left the group\" }");

            Assert.AreEqual(RealtimeEventKind.RoomEvent, ev.Kind);
            Assert.AreEqual("Ann left the group", ev.Text);
        }

        [TestMethod]
        public void ContactsChangedHasNoPayload()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"contacts.changed\" }");

            Assert.AreEqual(RealtimeEventKind.ContactsChanged, ev.Kind);
            Assert.IsNull(ev.RoomId);
            Assert.IsNull(ev.Message);
        }

        [TestMethod]
        public void CallActivePayloadIsFlat()
        {
            var json = @"{ ""t"": ""call.active"", ""roomId"": ""r1"", ""ringing"": false,
                ""startedBy"": ""u1"", ""startedByName"": ""Ann"", ""startedAt"": 1730000000000,
                ""participants"": [ ""u1"", ""u2"" ],
                ""states"": { ""u1:win7"": { ""mic"": true, ""cam"": false, ""screen"": false, ""reportAt"": 1730000000500 } } }";

            var ev = RealtimeEvent.Parse(json);
            var call = ev.AsCallState();

            Assert.AreEqual(RealtimeEventKind.CallActive, ev.Kind);
            Assert.IsNotNull(call);
            Assert.AreEqual("r1", call.RoomId);
            Assert.AreEqual("Ann", call.StartedByName);
            Assert.AreEqual(2, call.Participants.Count);
            Assert.IsTrue(call.States["u1:win7"].Mic);
            Assert.AreEqual(1730000000500L, call.States["u1:win7"].ReportAt);
        }

        [TestMethod]
        public void CallRingCarriesCaller()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"call.ring\", \"roomId\": \"r1\", \"fromUserId\": \"u1\", \"fromName\": \"Ann\", \"startedAt\": 1730000000000 }");

            Assert.AreEqual(RealtimeEventKind.CallRing, ev.Kind);
            Assert.AreEqual("u1", ev.FromUserId);
            Assert.AreEqual("Ann", ev.FromName);
        }

        [TestMethod]
        public void UnknownTypeIsNotAnError()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"something.new\", \"payload\": { \"a\": 1 } }");

            Assert.IsNotNull(ev);
            Assert.AreEqual(RealtimeEventKind.Unknown, ev.Kind);
            Assert.AreEqual("something.new", ev.Type);
            Assert.IsNotNull(ev.Raw["payload"]);
        }

        [TestMethod]
        public void MalformedInputReturnsNull()
        {
            Assert.IsNull(RealtimeEvent.Parse(null));
            Assert.IsNull(RealtimeEvent.Parse(""));
            Assert.IsNull(RealtimeEvent.Parse("   "));
            Assert.IsNull(RealtimeEvent.Parse("{ not json"));
            Assert.IsNull(RealtimeEvent.Parse("[1,2,3]"), "a JSON array is not a frame");
            Assert.IsNull(RealtimeEvent.Parse("42"));
        }

        [TestMethod]
        public void WrongFieldTypeDegradesInsteadOfThrowing()
        {
            var ev = RealtimeEvent.Parse("{ \"t\": \"read\", \"roomId\": \"r1\", \"at\": \"not-a-number\" }");

            Assert.AreEqual(RealtimeEventKind.Read, ev.Kind);
            Assert.IsNull(ev.At);
            Assert.AreEqual("r1", ev.RoomId);
        }

        [TestMethod]
        public void MissingTypeBecomesUnknown()
        {
            var ev = RealtimeEvent.Parse("{ \"roomId\": \"r1\" }");

            Assert.IsNotNull(ev);
            Assert.AreEqual(RealtimeEventKind.Unknown, ev.Kind);
            Assert.AreEqual(string.Empty, ev.Type);
        }
    }
}
