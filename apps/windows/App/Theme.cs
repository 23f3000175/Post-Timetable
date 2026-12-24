using System.Windows;
using System.Windows.Media;

namespace PostTimetable;

/// <summary>Three sets of colors. Mark: today. New: the New post button. Go: main buttons.</summary>
static class Theme
{
    static readonly string[] Keys = ["Ink", "Ink2", "Ground", "Paper", "Soft", "Soft2", "Line", "Edge", "Rail", "RailLine", "Mark", "MarkInk", "Mark2", "New", "New2", "Go", "Go2", "GoInk", "Bad", "Bad2", "Good", "Veil"];
    public static readonly (string Id, string Name, string[] Colors)[] All =
    [
        ("blossom", "Blossom", ["#2d3a35", "#5b6b64", "#e6ede2", "#ffffff", "#f0f5ed", "#e2ebde", "#dce5d8", "#9fb2a4", "#c9dac2", "#9db594", "#f6c0cc", "#3d2229", "#fde8ec", "#f2a9b9", "#ee98ab", "#35604f", "#294d3f", "#ffffff", "#b3261e", "#fbe6e3", "#2c7450", "#662d3a35"]),
        ("lagoon", "Lagoon", ["#1f3347", "#51667a", "#dfebf1", "#ffffff", "#edf5f9", "#dbe9f0", "#d3e1e9", "#92abbc", "#b5d9e4", "#83b3c2", "#ffd59b", "#402a0c", "#fff1dc", "#ffc27c", "#ffb35e", "#1f5f7a", "#174a60", "#ffffff", "#b3261e", "#fbe6e3", "#1f7355", "#661f3347"]),
        ("night", "Night", ["#e9efea", "#a6b5ad", "#151c1a", "#1f2826", "#2a3532", "#35423e", "#33403c", "#5d7068", "#2b3f38", "#4b655b", "#f2a9b9", "#33191f", "#4b343b", "#f2a9b9", "#f6bcc8", "#a9cfba", "#bddcca", "#15211b", "#ff9d92", "#4a2b28", "#8fd3ab", "#bb0a0f0d"]),
    ];

    public static SolidColorBrush Brush(string hex) { var b = new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex)); b.Freeze(); return b; }

    public static void Apply(string id)
    {
        var colors = (All.FirstOrDefault(t => t.Id == id) is { Colors: not null } t ? t : All[0]).Colors;
        for (var i = 0; i < Keys.Length; i++) Application.Current.Resources[Keys[i]] = Brush(colors[i]);
        X.Color = (Color)ColorConverter.ConvertFromString(id == "night" ? "#0b0e0d" : "#26292b");
    }

    public static string Color(string id, string key) => All.First(t => t.Id == id).Colors[Array.IndexOf(Keys, key)];
    public static Brush Platform(string p) => p switch { "youtube" => Yt, "instagram" => Ig, "facebook" => Fb, _ => X };
    // Darker at night, so it stands out from the panels.
    static readonly SolidColorBrush X = new();
    static readonly Brush Yt = Brush("#c93c37"), Ig = Brush("#ad4a8b"), Fb = Brush("#3f6cb8");
}
