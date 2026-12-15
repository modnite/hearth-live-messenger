using System;
using System.Collections.Generic;
using System.Text;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// The client's emoticon set, cut from the picker capture (`Assets\emoticons`).
    ///
    /// Codes are separated by '^' because the codes themselves contain pipes and
    /// semicolons (":|", ";)"); an empty code would match everywhere, so the parser
    /// also skips empties.
    /// </summary>
    internal static class EmoticonTable
    {
        private sealed class Entry
        {
            public Entry(string file, string codes)
            {
                File = file;
                Codes = codes.Split('^');
            }

            public string File { get; private set; }
            public string[] Codes { get; private set; }
        }

        // Index = number in the picker capture, in reading order.
        private static readonly Entry[] Entries =
        {
            new Entry("emo-01.png", ":)^:-)"),
            new Entry("emo-02.png", ":D^:-D^:d"),
            new Entry("emo-03.png", ";)^;-)"),
            new Entry("emo-04.png", ":O^:-O^:o"),
            new Entry("emo-05.png", ":P^:-P^:p"),
            new Entry("emo-06.png", "8)^8-)"),
            new Entry("emo-07.png", "3:)^3:-)"),
            new Entry("emo-08.png", ":S^:-S^:s"),
            new Entry("emo-09.png", ":'("),
            new Entry("emo-10.png", ":(^:-("),
            new Entry("emo-11.png", "|)^|-)^I-)"),
            new Entry("emo-12.png", ":|^:-|"),
            new Entry("emo-13.png", "O:)^O:-)"),
            new Entry("emo-14.png", ":@^:-@"),
            new Entry("emo-15.png", "8-|"),
            new Entry("emo-16.png", "<:o)"),
            new Entry("emo-17.png", "-|"),
            new Entry("emo-18.png", ":-#"),
            new Entry("emo-19.png", "8-X"),
            new Entry("emo-20.png", "%)"),
            new Entry("emo-21.png", ":'-)"),
            new Entry("emo-22.png", "(6)"),
            new Entry("emo-23.png", ":-O"),
            new Entry("emo-24.png", "(L)^(l)"),
            new Entry("emo-25.png", "(U)^(u)"),
            new Entry("emo-26.png", "(recycle)"),
            new Entry("emo-27.png", "(@)"),
            new Entry("emo-28.png", "(&)"),
            new Entry("emo-29.png", "(snail)"),
            new Entry("emo-30.png", "(sheep)"),
            new Entry("emo-31.png", "(S)^(s)"),
            new Entry("emo-32.png", "(*)"),
            new Entry("emo-33.png", "(#)"),
            new Entry("emo-34.png", "(rainbow)"),
            new Entry("emo-35.png", "(wizard)"),
            new Entry("emo-36.png", "(zombie)"),
            new Entry("emo-37.png", "(lips)"),
            new Entry("emo-38.png", "(F)^(f)"),
            new Entry("emo-39.png", "(W)^(w)"),
            new Entry("emo-40.png", "(cd)"),
        };

        /// <summary>Canonical code shown in the picker for an index.</summary>
        public static string CodeAt(int index)
        {
            if (index < 0 || index >= Entries.Length) return string.Empty;
            return Entries[index].Codes[0];
        }

        public sealed class Segment
        {
            public string Text { get; set; }
            public string Emoticon { get; set; }
            public bool IsEmoticon { get { return Emoticon != null; } }
        }

        /// <summary>
        /// Splits a message body into text and emoticon runs. Codes are matched
        /// longest-first and only at word boundaries so "18)" does not become a
        /// smiley.
        /// </summary>
        public static List<Segment> Parse(string text)
        {
            var segments = new List<Segment>();
            if (string.IsNullOrEmpty(text))
            {
                return segments;
            }

            var plain = new StringBuilder();
            var i = 0;
            while (i < text.Length)
            {
                string matched = null;
                var matchedLength = 0;

                foreach (var entry in Entries)
                {
                    foreach (var code in entry.Codes)
                    {
                        if (string.IsNullOrEmpty(code)) continue;
                        if (i + code.Length > text.Length) continue;
                        if (string.Compare(text, i, code, 0, code.Length, StringComparison.OrdinalIgnoreCase) != 0) continue;
                        if (code.Length > matchedLength)
                        {
                            matched = entry.File;
                            matchedLength = code.Length;
                        }
                    }
                }

                if (matched != null && matchedLength > 0 && IsBoundary(text, i))
                {
                    if (plain.Length > 0)
                    {
                        segments.Add(new Segment { Text = plain.ToString() });
                        plain.Clear();
                    }
                    segments.Add(new Segment { Emoticon = matched });
                    i += matchedLength;
                    continue;
                }

                plain.Append(text[i]);
                i++;
            }

            if (plain.Length > 0) segments.Add(new Segment { Text = plain.ToString() });
            return segments;
        }

        private static bool IsBoundary(string text, int start)
        {
            if (start > 0 && char.IsLetterOrDigit(text[start - 1])) return false;
            return true;
        }
    }
}
