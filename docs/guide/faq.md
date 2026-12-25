# Common questions

## Is it really free?

Yes. NexMap is open source, under the MIT licence. You can use it, change it and share it, for work too. There is no paid version, no account and no trial.

## Does it work without the internet?

Yes, all of it. Only looking for new versions uses the network, and NexMap asks you before it does that. See [Privacy and the network](privacy.md).

## What is the difference from the web app?

They are separate products by the same author. The [web app](https://nexmap.xyz/app/) runs in a browser. This one is installed, has a project library on your computer, and keeps versions and unsaved work there. **Their projects do not work with each other.** Rules files, lists and NexText do: see [Desktop and web projects](files.md#desktop-and-web-projects).

## Can I open files from Visio or draw.io?

Yes, as an [import](import.md). You get devices, links, zones and notes that NexMap understands, not a picture of the drawing. NexMap does not write those formats. To give a drawing to someone, [export](export.md) SVG, PDF or a web page.

## Can it find my network by itself?

No. NexMap never contacts your network. You can [paste what your switches print](import-from-devices.md), or import an [Nmap scan](import.md#nmap).

## Can two people work on one design?

Not at the same time. Take turns with the file. If you both changed it, [compare the two](versions.md#compare-with-a-file). There is no merging by itself.

## Can I keep my projects in a synced folder?

Yes. Choose it as your [library folder](settings.md#you-and-your-library). Let the sync finish before you open a project on another computer. Tasks, tags and versions stay on the computer where you made them.

## I forgot a password. What now?

Nothing can open the file without it. Look for an older copy without a password, in a backup or in someone's mail. [Passwords and safe copies](passwords.md) explains why there is no other way.

## How do I move to a new computer?

1. Install NexMap there and open it once. Then close it.
2. Copy the library folder and the app's own folder over: see [Where everything is kept](saving.md#where-everything-is-kept).
3. Open NexMap. If your user name differs, choose the library folder again in Settings.

To take only your designs, copy the library folder. For your preferences, use a [settings file](settings.md#take-your-settings-to-another-computer).

## My device is not in the list. What do I use?

Search for other words first. If there is nothing, use the nearest type, or **Device**, and say what it is in **Model** and **Role**. Then [suggest it](help.md#suggest-something).

## Why does my small network have a low score?

Because one box holds it together, as in most homes. The score measures how well a design copes with failure, and not how good it is. See [The soundness score](health-and-tests.md#the-soundness-score).

## Can I trust the path check?

It tells you about the design you drew: links, addresses, gateways and VLANs. It does not know your firewall rules or routes. If it says **Blocked**, something in the design needs a look. If it says **Reachable**, the design allows it, and your devices still have to.

## Can I use the pictures I export?

Yes, for anything. They are yours.

## Can cable lengths be in metres, or in feet?

Yes. NexMap goes by your computer's region. To choose for yourself, open the [settings](settings.md#canvas) and look for **Cable lengths**. Lengths you have already are converted.

## Which languages does it speak?

English. Names and notes in your designs can be in any language.

## Is it finished?

No. NexMap is new, and has not reached version 1.0. Keep [copies](saving.md#make-backups) of work you care about. What will not change is the promise that [your files keep opening](files.md#files-from-other-versions).

## How do I say thank you?

Tell someone who draws networks. A good [bug report](help.md#report-a-problem) helps just as much.
