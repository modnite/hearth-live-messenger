using System;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class BackoffTests
    {
        private static readonly TimeSpan Min = TimeSpan.FromSeconds(1);
        private static readonly TimeSpan Max = TimeSpan.FromSeconds(30);

        [TestMethod]
        public void FirstAttemptUsesTheFloor()
        {
            var delay = Backoff.Delay(0, Min, Max, 0, null);
            Assert.AreEqual(1000.0, delay.TotalMilliseconds, 0.001);
        }

        [TestMethod]
        public void AttemptsDouble()
        {
            Assert.AreEqual(1000.0, Backoff.Delay(0, Min, Max, 0, null).TotalMilliseconds, 0.001);
            Assert.AreEqual(2000.0, Backoff.Delay(1, Min, Max, 0, null).TotalMilliseconds, 0.001);
            Assert.AreEqual(4000.0, Backoff.Delay(2, Min, Max, 0, null).TotalMilliseconds, 0.001);
            Assert.AreEqual(8000.0, Backoff.Delay(3, Min, Max, 0, null).TotalMilliseconds, 0.001);
        }

        [TestMethod]
        public void CeilingHoldsForever()
        {
            Assert.AreEqual(30000.0, Backoff.Delay(5, Min, Max, 0, null).TotalMilliseconds, 0.001);
            Assert.AreEqual(30000.0, Backoff.Delay(60, Min, Max, 0, null).TotalMilliseconds, 0.001);
            Assert.AreEqual(30000.0, Backoff.Delay(int.MaxValue, Min, Max, 0, null).TotalMilliseconds, 0.001);
        }

        [TestMethod]
        public void NegativeAttemptTreatedAsFirst()
        {
            Assert.AreEqual(1000.0, Backoff.Delay(-5, Min, Max, 0, null).TotalMilliseconds, 0.001);
        }

        [TestMethod]
        public void JitterStaysWithinFloorAndCeiling()
        {
            var random = new Random(12345);
            for (int attempt = 0; attempt < 40; attempt++)
            {
                for (int i = 0; i < 50; i++)
                {
                    var delay = Backoff.Delay(attempt, Min, Max, 0.5, random);
                    Assert.IsTrue(delay >= Min, "delay below floor at attempt " + attempt);
                    Assert.IsTrue(delay <= Max, "delay above ceiling at attempt " + attempt);
                }
            }
        }

        [TestMethod]
        public void JitterActuallyVaries()
        {
            var random = new Random(7);
            var first = Backoff.Delay(3, Min, Max, 0.5, random);
            bool varied = false;
            for (int i = 0; i < 20; i++)
            {
                if (Backoff.Delay(3, Min, Max, 0.5, random) != first) { varied = true; break; }
            }
            Assert.IsTrue(varied, "jitter must not produce a fixed delay");
        }

        [TestMethod]
        public void DegenerateInputsAreSanitised()
        {
            Assert.AreEqual(0.0, Backoff.Delay(0, TimeSpan.Zero, TimeSpan.Zero, 0, null).TotalMilliseconds, 0.001);
            // max below min collapses to min
            Assert.AreEqual(1000.0, Backoff.Delay(0, Min, TimeSpan.Zero, 0, null).TotalMilliseconds, 0.001);
            // jitter fraction outside 0..1 is clamped rather than amplifying
            var delay = Backoff.Delay(1, Min, Max, 99, new Random(1));
            Assert.IsTrue(delay >= Min && delay <= Max);
        }
    }
}
