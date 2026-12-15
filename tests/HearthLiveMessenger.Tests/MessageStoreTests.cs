using System;
using System.Collections.Generic;
using System.Linq;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class MessageStoreTests
    {
        private static Message Msg(string id, long createdAt, string body = null)
        {
            return new Message { Id = id, RoomId = "r1", CreatedAt = createdAt, Body = body ?? id };
        }

        [TestMethod]
        public void AddOutOfOrder_KeepsChronologicalOrder()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("c", 3000));
            store.AddOrUpdate(Msg("a", 1000));
            store.AddOrUpdate(Msg("b", 2000));

            CollectionAssert.AreEqual(new[] { "a", "b", "c" }, store.Messages.Select(m => m.Id).ToArray());
            Assert.AreEqual(3, store.Count);
        }

        [TestMethod]
        public void SameTimestamp_OrdersByIdDeterministically()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("b", 500));
            store.AddOrUpdate(Msg("a", 500));
            store.AddOrUpdate(Msg("c", 500));

            CollectionAssert.AreEqual(new[] { "a", "b", "c" }, store.Messages.Select(m => m.Id).ToArray());
        }

        [TestMethod]
        public void DuplicateId_IsRefreshedNotDuplicated()
        {
            var store = new MessageStore();
            Assert.IsTrue(store.AddOrUpdate(Msg("a", 1000, "first")));
            Assert.IsFalse(store.AddOrUpdate(Msg("a", 1000, "edited")));

            Assert.AreEqual(1, store.Count);
            Assert.AreEqual("edited", store.Find("a").Body);
        }

        [TestMethod]
        public void UpdatedTimestamp_ResortsMessage()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("a", 1000));
            store.AddOrUpdate(Msg("b", 2000));
            store.AddOrUpdate(Msg("a", 3000));

            CollectionAssert.AreEqual(new[] { "b", "a" }, store.Messages.Select(m => m.Id).ToArray());
        }

        [TestMethod]
        public void Remove_DeletesByIdAndReturnsWhetherItExisted()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("a", 1000));
            store.AddOrUpdate(Msg("b", 2000));

            Assert.IsTrue(store.Remove("a"));
            Assert.IsFalse(store.Remove("a"));
            Assert.AreEqual(1, store.Count);
            Assert.IsNull(store.Find("a"));
            CollectionAssert.AreEqual(new[] { "b" }, store.Messages.Select(m => m.Id).ToArray());
        }

        [TestMethod]
        public void NullOrEmptyIds_AreIgnored()
        {
            var store = new MessageStore();
            Assert.IsFalse(store.AddOrUpdate(null));
            Assert.IsFalse(store.AddOrUpdate(new Message { Id = null, CreatedAt = 1 }));
            Assert.IsFalse(store.AddOrUpdate(new Message { Id = "", CreatedAt = 1 }));
            Assert.AreEqual(0, store.Count);
        }

        [TestMethod]
        public void NewestAndOldest_ReflectOrder()
        {
            var store = new MessageStore();
            Assert.IsNull(store.NewestAt);
            Assert.IsNull(store.OldestAt);
            Assert.IsNull(store.Newest);

            store.AddOrUpdate(Msg("b", 2000));
            store.AddOrUpdate(Msg("a", 1000));

            Assert.AreEqual(2000L, store.NewestAt);
            Assert.AreEqual(1000L, store.OldestAt);
            Assert.AreEqual("b", store.Newest.Id);
        }

        [TestMethod]
        public void Since_IsExclusiveAtTheBoundary()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("a", 1000));
            store.AddOrUpdate(Msg("b", 2000));
            store.AddOrUpdate(Msg("c", 3000));

            var after = store.Since(2000);
            CollectionAssert.AreEqual(new[] { "c" }, after.Select(m => m.Id).ToArray());
        }

        [TestMethod]
        public void ReplaceAll_ResetsAndReorders()
        {
            var store = new MessageStore();
            store.AddOrUpdate(Msg("old", 1));

            store.ReplaceAll(new[] { Msg("b", 20), Msg("a", 10) });

            CollectionAssert.AreEqual(new[] { "a", "b" }, store.Messages.Select(m => m.Id).ToArray());
            Assert.IsNull(store.Find("old"));
        }

        [TestMethod]
        public void Compare_NullSafeAndTimeFirst()
        {
            Assert.AreEqual(0, MessageStore.Compare(null, null));
            Assert.IsTrue(MessageStore.Compare(null, Msg("a", 1)) < 0);
            Assert.IsTrue(MessageStore.Compare(Msg("a", 1), null) > 0);
            Assert.IsTrue(MessageStore.Compare(Msg("z", 1), Msg("a", 2)) < 0);
            Assert.IsTrue(MessageStore.Compare(Msg("z", 2), Msg("z", 2)) == 0);
        }
    }
}
