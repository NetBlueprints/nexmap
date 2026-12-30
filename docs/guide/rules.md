# Rules in plain words

A rule is something your design has to keep. Say it in a sentence. NexMap checks it as you work, and tells you what breaks it.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/rules-dark.webp"><img src="images/rules-light.webp" alt="The Rules panel: rules with switches, whether each is kept, and a box to add one in plain words"></picture>

## Switch on a ready-made rule

Open **Rules** below the drawing. Four are there already:

| Rule | What it means |
| --- | --- |
| No single point of failure | No device cuts others off from the network when it fails. |
| Every device is addressed | Every device that can have a management address has one. |
| Every device is named | No device is left without a name. |
| Every subnet has a gateway | Every subnet names a gateway address. |

## Say your own

1. Type it under **Say it in plain words**. As you type, NexMap shows how it understands you.
2. Choose **Add**, or press <kbd>Enter</kbd>.

You can also type a rule in **Search and commands**.

NexMap knows devices by their **Role**. A device without a role goes by its type, so `every switch` works before you have filled in any role. Plurals and capitals do not matter.

A type goes by every name that NexMap shows for it, and by the usual other ones: a **Desktop** is also a `pc` or a `computer`, and an **Access point** an `ap`. `phone` is a phone on a desk, and a `smartphone` or a `tablet` has its own word. `device` is every device, whatever its role. The names of types need no quotes, even in several words, as in `every access point`. Put quotes round any other name of several words. If you have the rule already under another name, such as `desktop` for `pc`, NexMap says so and as which, and doesn't add it twice.

Some words stay apart, because many people mean two things by them: `workstation` and `pc`, `nvr` and `dvr`, `ids` and `ips`, `website` and `web app`. As long as no role is filled in, either word finds every device of the type. A device with the role **Workstation** is not a `pc`, though, so a rule about workstations is added beside the same one about PCs.

NexMap reads a sentence exactly, or not at all. It does not guess. These are the five kinds.

[<picture><source media="(prefers-color-scheme: dark)" srcset="images/film-rules-in-plain-words-dark.webp"><img src="images/film-rules-in-plain-words-light.webp" alt="Film, no sound: a rule about names is typed as a sentence, and a server gets a new name to keep it"></picture>](https://nexmap.xyz/docs/desktop/rules/#film-rules-in-plain-words)

### How many there must be

```rules
at least 2 firewalls
we need at least 2 "core switch"
```

### What must be connected

```rules
every access connects to at least 2 core
each server links to 2 switches
```

It counts direct links to different devices.

### What must be kept apart

```rules
no guest may reach internal
guests must not reach internal
isolate guest from internal
```

> [!WARNING]
> This rule asks whether there is any way through the drawing from one to the other, through whatever devices. It knows nothing of firewall rules. If guests and staff share a firewall, the rule is broken, even if the firewall keeps them apart.

### Where addresses must be

```rules
every camera lives in CCTV
every camera is on VLAN 30
all cameras in subnet 10.20.30.0/24
```

The place is a subnet's name, its range, or a VLAN. For a VLAN, the switch port has to be on it too.

### Name devices by a pattern

```rules
every firewall is named FW-#
name every "access switch" like ACC-#
```

`#` stands for a number, and `*` for any text. A pattern with one `#` and no `*` also decides what new devices are called.

## Take up what is true already

**Already true of this design** lists rules that your design keeps without having said so. Choose **Keep it** for those that matter, so that a later change cannot break them unseen.

## When a rule is broken

The rule says how much is left to do, such as **3 to fix** or **1 short**. On the drawing, a small mark stands on each device that breaks one.

- **Why** lists what breaks it. Click a line to go there.
- **Fix** works out how to put it right, and shows you the changes first. If there is a real choice, it asks.
- **Fix all**, or the command **Fix the rules**, does this for every broken rule.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/rulesfix-dark.webp"><img src="images/rulesfix-light.webp" alt="The window that lists what would be changed to keep the rules, before anything happens"></picture>

NexMap says what it leaves alone, and why. It never makes a repair that would break another rule you keep.

**-** and **+** change the number a rule asks for. The cross removes the rule. **Not checked** means that a rule is half written, or comes from a newer version.

**No device matches** means that a rule found nothing to check, so it is neither kept nor broken. **Why** says what is missing. A device that has a role goes by its role, and no longer by its type: once a server has the role "Recording", "every server lives in Doors" passes it by. A rule that asks for a number, such as "at least 2 firewalls", is broken when there are none.

**Make a task** beside a broken rule puts it on the list of the project, and [NexMap ticks it](tasks.md#make-a-task-of-what-nexmap-finds) once the rule is kept.

## Enforce a rule

Switch on **Enforce** to be held to it. NexMap then takes back any edit that would break the rule, and tells you which rule it was. If you mean it, choose **Make it anyway** in that message. The command is **Make the change a rule took back**. It makes the change and stops enforcing the rule, as one step.

A rule that is broken already does not get in your way until it is kept again.

Before you delete something, NexMap shows which rules it would break. The inspector also says it, under **Rules**: what a device **Breaks**, and what it **Holds up**.

## Use rules in another project

- **Save rules**, or **Save the rules as a file**, writes them to a `.nexrules` file.
- **Load rules**, or **Load rules from a file**, adds the rules in such a file. It also reads the rules out of another NexMap project. You see them first. Rules you have already are not added twice.

A file can hold up to 500 rules. The web app reads and writes the same files.

You can hand rules over too: **Export**, then **Rules**, lists each rule, whether it holds and what breaks it.
