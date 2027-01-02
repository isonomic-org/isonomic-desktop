# Opening Isonomic Test the first time

Isonomic Test is for trying Isonomic with test accounts. It is an app of its own, beside Isonomic: it keeps its own data and changes nothing of Isonomic's.

It is not signed with an Apple developer identity, so macOS stops it the first time.

1. Drag **Isonomic Test** into **Applications**, then open it from there.
2. macOS says it can't check the app for malicious software. Choose **Done**.
3. Open **System Settings**, then **Privacy & Security**. Scroll down to the message about Isonomic Test and click **Open Anyway**. Enter your password if asked.
4. Open Isonomic Test again and click **Open**.

## Signing in

- **Email:** if the note on the sign-in step says the code is emailed, this build signs in to a test service: use your own address, and the code comes to your inbox. Such a build needs the test service's key on the first line of the file `~/Library/Application Support/Isonomic/Isonomic Test sign-in key`; you get the key from whoever runs the test service. Without it, only staying local is offered. Otherwise use a test address that ends in `.test`, such as `ana@home.test`. No mail is sent then: the window shows the code.
- **Wallet:** where the sign-in step offers **Connect wallet**, scan its QR code with the wallet on your phone. It asks for one signature, with no fee.

The app keeps one account at a time. To try another, or to see the first start again, choose **Start Over with Another Test Account** in the **Isonomic Test** menu at the top of the screen, then open the app again. Nothing is deleted: what was there stays in a folder beside the new one. Models have to be downloaded again.

Unless the build emails the code, never use your own email address.
