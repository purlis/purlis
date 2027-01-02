# What the App Store is told about the iPhone app's data

For whoever submits the iPhone app. App Store Connect asks these under **App Privacy**. The answers
match the privacy manifest in the app, `ios/App/PrivacyInfo.xcprivacy`, and the notice a person reads
in it, [`PRIVACY.md`](../PRIVACY.md). Change all three together. `ios/Tests/UsageDataTests.swift` holds
the manifest.

They describe a build that can send Usage data: one made with the key
([The iPhone app](../ios/README.md#usage-data)). Apple asks for what an app may collect, so they stand
although nothing is sent before a person says yes.

| Question                                                        | Answer                                                                            |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Do you or your third-party partners collect data from this app? | **Yes**                                                                           |
| Which data?                                                     | **Usage Data: Product Interaction**, and **Identifiers: Device ID**. Nothing else |
| What is Product Interaction used for?                           | **Analytics**, and nothing else                                                   |
| Is Product Interaction linked to the user's identity?           | **No**                                                                            |
| Is Product Interaction used for tracking?                       | **No**                                                                            |
| What is Device ID used for?                                     | **Analytics**, and nothing else                                                   |
| Is Device ID linked to the user's identity?                     | **No**                                                                            |
| Is Device ID used for tracking?                                 | **No**                                                                            |
| Privacy policy URL                                              | <https://github.com/purlis/purlis/blob/main/PRIVACY.md>                           |

## Why these

- **Product Interaction** is the daily summary: which agents were used, whether chats and change review
  were used 0, 1, 2–5 or 6 or more times, and where the person got stuck.
- **Device ID** is the random ID each send carries. purlis makes it after a yes and takes it from
  nothing on the phone. It is not Apple's advertising or vendor identifier.
- **Not linked**: there is no account, and neither the ID nor an event names the person, their computer
  or their other devices.
- **Not tracking**: nothing is joined with another company's data, and nothing goes to a data broker or
  an advertiser. So the app shows no App Tracking Transparency prompt.
- **No location**: the service sees the phone's IP address as it connects, does not store it and looks
  up no place from it.
- **Pairing, chats and approvals are not collected.** They go between the phone and the person's own
  computer, and purlis's makers receive none of it.

In anything else you write for the store, call this data pseudonymous. An ID lasts up to 13 months, so
one phone's sends can be told to be the same phone's.

## The privacy policy URL

Give App Store Connect <https://github.com/purlis/purlis/blob/main/PRIVACY.md>, the notice's public
address in this repository. Both apps read the notice from their own build and no word of it names
an address, so moving it to a website later changes only this field and asks nobody again
(`crates/usage-data/tests/it/moving_the_notice_asks_nobody_again.rs`).

## Before submitting a build that can send

1. `PRIVACY.md` has no "To be completed" left and names the address to write to. The build stops
   otherwise.
2. The privacy policy URL shows that same text.
3. In Xcode, **Product > Archive**, then **Generate Privacy Report** on the archive, shows these two
   kinds of data and no other.
