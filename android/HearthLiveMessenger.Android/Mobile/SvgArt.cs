using System;
using Avalonia.Markup.Xaml;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// XAML: Source="{m:Art contact-header}" loads Assets/contact-header through
    /// <see cref="Rendering.AppImages.Load"/>, which prefers the shared vector redraw
    /// (Assets/svg/contact-header.svg) and falls back to the PNG.
    /// </summary>
    public sealed class ArtExtension : MarkupExtension
    {
        public ArtExtension() { }
        public ArtExtension(string name) { Name = name; }

        public string Name { get; set; }

        public override object ProvideValue(IServiceProvider serviceProvider)
            => Rendering.AppImages.Load("Assets/" + Name + ".png");
    }
}
