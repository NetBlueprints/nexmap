# Import a table of services

Many offices keep a list of what runs on their servers, in Excel or on a wiki page. Bring it in, and [Lifelines](services.md) shows what runs where, what needs what, and what stops together.

<picture><source media="(prefers-color-scheme: dark)" srcset="images/importservices-dark.webp"><img src="images/importservices-light.webp" alt="A table of 40 services being imported: seven names that NexMap asks about on the left, each with what it could be, and the machines, people and services it would add on the right"></picture>

1. In Lifelines, choose **Bring in a table**, or run **Import** from anywhere.
2. Choose the workbook (`.xlsx`) or the CSV file, or copy the rows and paste them. Pasted into [Type in what there is](typing.md), a table goes to the same window.
3. Look at what NexMap understood, answer what it asks, and choose **Import**.

Nothing changes before that, and it is one step for **Undo**.

```csv
Service,Runs on,Needs,Owner,Priority,Address,Notes
DNS,dc-1,,IT team,1,10.20.0.10,
File shares,files-1,DNS,IT team,1,10.20.0.20,Homes and groups
Mail,Cloud,"Internet, DNS",Robin Vale,1,mail.example.net,
Door access,dc-1,"DNS; File shares",Robin Vale,2,,
```

## The columns

Names of columns are found in English, German, French, Spanish and Dutch, and also in a line further down, below a title. If a heading says nothing, NexMap looks at what stands in the column, and says so. Under **Match the columns** you can choose another one for each field.

| Field | Columns it finds by itself, such as |
| --- | --- |
| **Name** (needed) | service, application, system, software, VM, Dienst, Anwendung |
| **Type** | type, kind, category. Any name that Lifelines knows. |
| **Runs on** | runs on, host, server, machine, installed on, where |
| **Can move to** | can move to, failover to, standby host |
| **Needs** | needs, depends on, dependencies, requires, braucht |
| **Better with** | better with, nice to have |
| **Owner** | owner, looked after by, responsible, contact, team |
| **Priority** | priority, criticality, importance, tier |
| **Start again** | start order, boot order, restart order. The lowest number comes first. |
| **Address** | address, URL, IP, FQDN (the full name of a host, such as `nas.example.com`) |
| **Ports** | ports, port. `443, 53/udp` and `8000-8010` are read. |
| **Status** | status, state, powerstate |
| **Notes** | notes, comments, description |

If a workbook has several sheets, NexMap takes the first one with such columns, and you can choose another under **The sheet**. If another table begins further down on the same sheet, choose its line under **The names of the columns are in**.

A cell that spans several rows counts for each of them. If your table leaves **Runs on** blank where it is the same as in the row above, switch on **Blank means as above**.

## Several things in one cell

`DNS, DC01; mail` are three needs, and so are three lines in one cell, with or without dashes. `DNS or DC02` is one need that either can meet. `(optional)` behind a name makes it something the service works better with, as in a column **Better with**. `two of DC01, DC02, DC03` is one need that takes two of them, and goes on to the end of the line or the next semicolon. `Internet` is the internet. A dash, `none` and `n/a` are nothing, and `?` and `TBD` are named as not known yet.

A stroke, as in `DC01/DC02`, can mean both or either. Choose **Both are needed** or **One is enough** once for the whole table.

## What NexMap asks

Few people write a name twice the same way. A name counts as found if only capitals, spaces and dashes differ. If it is only near, as `DCO1` is to `DC01`, or fits nothing, it stands under **What only you know**, once for the whole table, with its rows:

- Press what NexMap proposes, if that is it.
- Or open the menu and choose something else from your design, **A new machine** or **Leave it out**. For a name under **Needs** there is **A new service** too.

You need not answer everything. A name that stays open comes in as it is written. Lifelines lists it under **Names from your table** when nothing is chosen, and one answer there counts wherever the name stands. Until then it says that this is not known yet, and does not guess.

### Priority

Is 1 the most urgent or the least? NexMap shows the words of your table and asks once: press **1 comes first** or **3 comes first**. Words such as `high` and `low` need no question, and you can still turn them round. A word that does not fit the others, such as `1` among `High` and `Low`, is asked about by itself. Until you answer, those services have no order, and the list of what was left out says so.

From that, each service is started again **First, with all that it needs**, **Soon after** or when **It can wait**. [What to bring back first](services.md#what-stops-if) follows it, but never puts anything before what it needs. If your table wants that, Lifelines says so. The word from your table stays beside it. Choose **No order, only the words** if yours means something else.

## Machines and people

Machines that are not in your design are listed first, and come in with the table. Their kind is taken from the name, such as `nas-2` or `LAPTOP-3`, and is a server where that says nothing. Untick those you do not want, or all with **Untick these**. What runs on them then has no place yet.

The same goes for people and teams under **Owner**. `Lena Vogt <lena@example.com>` is Lena Vogt, with her address. For services in the cloud, write `Cloud` or `SaaS`, or a name such as `Microsoft 365`.

## A list of virtual machines

What your hypervisor exports, the program that runs the virtual machines, works the same way: the name of each machine, its host and its address. Import it first. The services in your next table then find the machines they run on.

```csv
VM,Host,IP address,Powerstate
vm-erp,host-a,10.20.0.31,poweredOn
vm-web,host-b,10.20.0.32,poweredOn
```

## The same table again

NexMap uses the priorities and start order already in your design to tell which end of the numbers comes first. When **After a power cut** comes from **Priority** and both change, they are offered together.

Import it as often as you like: nothing comes twice. What your design does not know yet is added. Where it says something else, the line shows what was and what the table says now. It is ticked only if nothing of yours is replaced, so go through **Conflicts** and tick what the table knows better.

What looks like a password is left out and named, as [everywhere](privacy.md#passwords-in-a-design).

> [!TIP]
> The list of services under **Export** has these columns too. Take it along, let others fill it in, and bring it back.
