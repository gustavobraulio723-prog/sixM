---
title: FAQ
description: Frequently asked questions about multiSIX for players, server owners and developers.
---
# FAQ

## Players

### When can I download multiSIX?
The launcher is still in testing. The download opens on [multisix.net](/) when it is ready. Join the [Discord](https://discord.gg/T4jbvQJPBG) to hear first.

### Do I need GTA VI?
Yes, your own copy, installed and intact. multiSIX does not include or distribute game files, and the launcher does not change them.

### Is it free?
Playing and hosting are free.

### Do I need an account?
No. You pick a player name. The launcher creates a private license key for your PC that servers use to recognise you.

### Which languages are there?
English (default), Português and Français, for the launcher, the game screens and translated server resources.

### Can I get banned from GTA Online for using multiSIX?
multiSIX does not connect to Rockstar's online services. Always follow the rules of the games and services you use.

## Server owners

### What do I need to host?
A Windows or Linux machine and port 30120 open for UDP and TCP. The server does not run the game and needs no graphics card.

### How many players can join?
Servers are built for 32 to 64 players; `maxPlayers` defaults to 64. Each player receives the people and entities near them, so bandwidth grows with crowding, not with the whole server.

### Can I make my server private?
Yes: set a `password`, turn on the `whitelist`, or both. See [Administration](/docs/administration).

### Will my server appear in the launcher's list?
Players can always join by IP. Listing on the public server list is controlled by the `master` setting.

## Developers

### Can I use my FiveM scripts?
Server logic usually ports with few changes. Client code that calls game natives needs to be rewritten with multiSIX functions or NUI. See [Coming from FiveM](/docs/coming-from-fivem).

### Which languages can I script in?
Lua 5.4.

### Can I call any GTA VI native?
No. Scripts get a curated set of functions, and new ones are added as they are verified in the game. See [Client functions](/docs/client-functions).

### Is multiSIX open source?
Not at the moment. The resource format and the APIs are documented here so anyone can build on them.

## About

### Is multiSIX made by Rockstar Games?
No. multiSIX is an independent project. It is not affiliated with, endorsed or sponsored by Rockstar Games or Take-Two Interactive.
