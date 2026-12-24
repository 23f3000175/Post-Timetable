# Connecting accounts

Every app works without a connected account: at the set time it reminds you, and you post by hand. Connect an account and its posts go out by themselves. The apps show these steps under Accounts, with links.

Accounts are connected separately on each device. Client secrets and access tokens belong in the app only, never in this repository.

## Facebook and Instagram

You need a Facebook Page. Instagram must be a professional account that is linked to that Page.

1. Create an app at [Meta for Developers](https://developers.facebook.com/apps/), with the use cases for managing a Page and Instagram content.
2. Copy the App ID and App secret from App settings > Basic.
3. In the [Graph API Explorer](https://developers.facebook.com/tools/explorer/), add these permissions: `pages_show_list`, `pages_read_engagement`, `pages_manage_posts`, `instagram_basic`, `instagram_content_publish`, `business_management`.
4. Generate a token, tick your Page and Instagram account, and paste the token into the app.
5. Switch the Meta app from Development to Live. Until then, only you can see what it posts.

## YouTube

1. Create a project in [Google Cloud](https://console.cloud.google.com/projectcreate) and turn on the YouTube Data API v3.
2. Fill in the Google Auth Platform details, choose External, and press Publish app.
3. Create a client of the type **Desktop app**, also for the Android app, and paste its ID and secret into the app.

Google keeps uploads from new projects private until the project passes a free [audit](https://support.google.com/youtube/contact/yt_api_form).

## X

1. Create an app in the [X developer console](https://console.x.com/) and add credits.
2. In its user authentication settings, choose Read and write, and the type Web App.
3. Set the callback URL to `http://127.0.0.1:4680/auth/x/callback`.
4. Paste the OAuth 2.0 client ID and secret into the app.
