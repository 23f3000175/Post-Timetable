using System.Windows;
using System.Windows.Controls;
using PostTimetable.Core;

namespace PostTimetable;

sealed partial class MainWindow
{
    readonly List<Func<bool>> _forms = []; // is something typed in a form?
    List<MetaPage>? _pages;
    SignIn? _signIn;
    string? _signingIn;

    static Border Tinted(UIElement child, bool bad = false) { var b = Ui.Card(child, bad ? "Bad2" : "Mark2", 12, new Thickness(14, 11, 14, 11)).At(t: 12); b.MaxWidth = 620; b.HorizontalAlignment = HorizontalAlignment.Left; return b; }
    static Border Article(bool first, params UIElement?[] items) => new Border { Child = Ui.Col(items), BorderThickness = new Thickness(0, first ? 0 : 1, 0, 0), Padding = new Thickness(0, first ? 0 : 22, 0, 26) }.Color(Border.BorderBrushProperty, "Line");
    static UIElement Heading(string text, params string[] codes) => Ui.Row(8, [.. codes.Select(c => Ui.Code(c)), Ui.Text(text, 20, FontWeights.Bold)]);
    static StackPanel Steps(params TextBlock[] steps) => Ui.Col([.. steps.Select((s, i) => (UIElement)Ui.Columns("24,*", Ui.Text($"{i + 1}."), s).At(t: 7))]).At(t: 6);

    UIElement Accounts()
    {
        _forms.Clear();
        var (fb, ig, yt, x) = (Db.Accounts.GetValueOrDefault(Platforms.Facebook), Db.Accounts.GetValueOrDefault(Platforms.Instagram), Db.Accounts.GetValueOrDefault(Platforms.YouTube), Db.Accounts.GetValueOrDefault(Platforms.X));

        void Disconnect(params string[] ps) { foreach (var p in ps) Engine.Disconnect(p); Toast("Disconnected. Its posts are now reminders."); }
        UIElement? Connected(string p, Account? a) => a is null ? null : Ui.Col(a.Problem is null ? null : Tinted(Ui.Text(a.Problem), true), Ui.Rich($"Connected to *{a.Label}*").At(t: 10), Left(Ui.Btn("Disconnect", () => Disconnect(p), "BtnWarn")).At(t: 10));
        static Button Left(Button b) { b.HorizontalAlignment = HorizontalAlignment.Left; return b; }

        UIElement HowTo(bool done, UIElement inside)
        {
            if (!done) return Ui.Col(Ui.Bold("How to connect").At(t: 10), inside);
            var again = new Border { Child = inside, Visibility = Visibility.Collapsed };
            Button? b = null;
            b = Ui.Btn("Connect again", () => { again.Visibility = Visibility.Visible; b!.Visibility = Visibility.Collapsed; }, "Link").At(t: 14);
            return Ui.Col(Left(b), again);
        }

        UIElement Form(string button, Func<string[], Task> go, params (string Label, bool Secret)[] fields)
        {
            var read = new List<Func<string>>();
            var col = new StackPanel { MaxWidth = 460, HorizontalAlignment = HorizontalAlignment.Left, Width = 460, Margin = new Thickness(0, 14, 0, 0) };
            foreach (var (label, secret) in fields)
            {
                col.Children.Add(Ui.Bold(label).At(t: 8, b: 3));
                if (secret) { var b = new PasswordBox { FontSize = 15 }.Named(label); read.Add(() => b.Password.Trim()); col.Children.Add(b); }
                else { var b = new TextBox { FontSize = 15 }.Named(label); read.Add(() => b.Text.Trim()); col.Children.Add(b); }
            }
            _forms.Add(() => read.Any(r => r().Length > 0));
            Button? press = null;
            press = Ui.Btn(button, () => Try(async () =>
            {
                press!.IsEnabled = false;
                try { await go([.. read.Select(r => r())]); _forms.Clear(); Draw(); }
                finally { press.IsEnabled = true; }
            }), "BtnGo");
            col.Children.Add(Left(press).At(t: 14));
            return col;
        }

        async Task Browser(string p, string id, string secret)
        {
            if (id.Length == 0 || (p == Platforms.YouTube && secret.Length == 0)) throw new UserError("Paste both the client ID and the client secret.");
            _signIn?.Dispose();
            using var signIn = _signIn = new SignIn();
            _signingIn = p;
            Toast($"Finish signing in to {Platforms.Name(p)} in your browser.");
            try
            {
                Engine.Connect(p, await signIn.Run(p, id, secret, Ui.OpenWeb));
                Bring();
                Toast($"{Platforms.Name(p)} is connected. Its waiting posts will now go out by themselves.");
            }
            catch (UserError) when (_signIn != signIn) { } // replaced by a newer one
            finally { if (_signIn == signIn) { _signingIn = null; _signIn = null; } }
        }

        async Task FromMeta(string[] f)
        {
            if (f.Any(v => v.Length == 0)) throw new UserError("Fill in all three boxes.");
            _pages = await Meta.PagesFor(f[0], f[1], f[2]);
            if (_pages.Count == 1) Use(_pages[0]);
        }
        void Use(MetaPage g)
        {
            _pages = null;
            Engine.UsePage(g);
            Toast(g.InstagramName is null ? $"Connected {g.Name}. No Instagram account is linked to it." : $"Connected {g.Name} and @{g.InstagramName}. Waiting posts will now go out by themselves.");
        }

        UIElement? meta = fb is null && ig is null ? null : Ui.Col(
            Ui.Rich($"Facebook Page: *{fb?.Label ?? "not connected"}*").At(t: 8), Ui.Rich($"Instagram: *{ig?.Label ?? "no professional account is linked to this Page"}*"),
            (fb?.Problem ?? ig?.Problem) is { } problem ? Tinted(Ui.Text(problem), true) : null,
            Left(Ui.Btn("Disconnect", () => Disconnect(Platforms.Facebook, Platforms.Instagram), "BtnWarn")).At(t: 10));
        UIElement? choose = _pages is null ? null : Ui.Col(Ui.Bold("Which Page should posts go to?").At(t: 14, b: 8), Ui.Wrap(8, [.. _pages.Select(g => Ui.Btn(g.InstagramName is null ? g.Name : $"{g.Name} and @{g.InstagramName}", () => Try(() => { Use(g); Draw(); })))]));

        var page = Ui.Col(
            Ui.Text("You can use Post Timetable without connecting anything: at the set time it reminds you, with the text and files ready to post by hand. Connect an account and its posts go out by themselves. Each platform needs a one-time setup on its own developer site.").At(b: 22),
            Article(true, Heading("Facebook and Instagram", Platforms.Facebook, Platforms.Instagram), meta, choose, HowTo(fb is not null, Ui.Col(
                Tinted(Ui.Text("Posts go to a Facebook Page, not a personal profile. Instagram must be a professional account (creator or business) that is linked to that Page.")),
                Steps(
                    Ui.LinkTo("Go to ", "Meta for Developers", "https://developers.facebook.com/apps/", " and create an app. Pick the use cases for managing a Page and for managing Instagram content."),
                    Ui.Text("In the app, open App settings, then Basic. Copy the App ID and App secret into the boxes below."),
                    Ui.LinkTo("Open the ", "Graph API Explorer", "https://developers.facebook.com/tools/explorer/", " and pick your app. Add these permissions: pages_show_list, pages_read_engagement, pages_manage_posts, instagram_basic, instagram_content_publish, business_management."),
                    Ui.Text("Press Generate Access Token, tick your Page and Instagram account, then paste the token below."),
                    Ui.Text("Switch the app from Development to Live in its dashboard. Meta asks for a link to a privacy policy first. Until the app is Live, only you can see what it posts.")),
                Form("Connect Facebook and Instagram", FromMeta, ("App ID", false), ("App secret", true), ("Access token", true))))),
            Article(false, Heading("YouTube", Platforms.YouTube), Connected(Platforms.YouTube, yt), HowTo(yt is not null, Ui.Col(
                Tinted(Ui.LinkTo("Google keeps videos from new API projects private until it has audited the project. The ", "audit form", "https://support.google.com/youtube/contact/yt_api_form", " is free, but approval takes time. Until then, YouTube works best as a reminder.")),
                Steps(
                    Ui.LinkTo("In ", "Google Cloud", "https://console.cloud.google.com/projectcreate", ", create a project."),
                    Ui.LinkTo("Turn on the ", "YouTube Data API v3", "https://console.cloud.google.com/apis/library/youtube.googleapis.com", " for it."),
                    Ui.LinkTo("Open the ", "Google Auth Platform", "https://console.cloud.google.com/auth/overview", " and fill in the app details. Choose External."),
                    Ui.Text("Under Audience, press Publish app. If you leave it in Testing, you must add yourself as a test user and sign in again every 7 days."),
                    Ui.Text("Under Clients, create a client of the type Desktop app. Copy its ID and secret below."),
                    Ui.Text("Google warns that the app isn't verified. It's your own app, so choose Advanced and carry on.")),
                Form("Sign in with Google", f => Browser(Platforms.YouTube, f[0], f[1]), ("Client ID", false), ("Client secret", true))))),
            Article(false, Heading("X", Platforms.X), Connected(Platforms.X, x), HowTo(x is not null, Ui.Col(
                Tinted(Ui.Text("X charges for automatic posting: about $0.015 a post, or $0.20 if it has a link. You buy credits in advance. Reminders are free.")),
                Steps(
                    Ui.LinkTo("Sign in to the ", "X developer console", "https://console.x.com/", ", create an app, and add credits."),
                    Ui.Text("Open the app's user authentication settings. Choose Read and write, and the type Web App."),
                    Ui.Text("Set the callback URL to the address below."),
                    Ui.Text("Copy the OAuth 2.0 client ID and client secret below.")),
                Callback(),
                Form("Sign in with X", f => Browser(Platforms.X, f[0], f[1]), ("Client ID", false), ("Client secret", true)))),
                LongPosts().At(t: 16)));
        page.Margin = new Thickness(20, 0, 20, 30); page.MaxWidth = 720; page.HorizontalAlignment = HorizontalAlignment.Left;
        return Stack(Head("Accounts"), Page(page));

        UIElement Callback()
        {
            var url = SignIn.Callback(Platforms.X);
            var b = new TextBox { Text = url, IsReadOnly = true, Width = 330, FontSize = 14 }.Named("Callback URL");
            return Ui.Row(8, b, Ui.Btn("Copy", () => Try(() => { Clipboard.SetDataObject(url, true); Toast("Address copied."); }))).At(24, 8);
        }
        CheckBox LongPosts()
        {
            var c = new CheckBox { Content = "I have X Premium, so allow posts over 280 characters", IsChecked = Db.Settings.XLong, FontSize = 15 };
            c.Click += (_, _) => Engine.ChangeSettings(s => s.XLong = c.IsChecked == true);
            return c;
        }
    }
}
