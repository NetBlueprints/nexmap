# Every type of device

NexMap draws 91 types of device, in the groups the library shows. Most come in several **looks**: the forms that kind of thing has in life. A look changes how a device is drawn and nothing else. The first look listed is the usual one. [Add and describe devices](devices.md) shows how to add one and choose its look.

The words in the second column stand for the type in [NexText](nextext.md); any of them will do. The word after each look is what NexText and spreadsheets call it, as in `camera Yard-1 look=dome`.

> [!TIP]
> Not sure what to pick? Search the library for what you call the thing. It also knows other words, such as wifi, till and cctv. **Device**, in the first group, suits anything that has no type of its own.

## Common

| Type | In NexText | Looks |
| --- | --- | --- |
| Router | `router` `r` `rtr` | Wi-Fi router `wifi`; Rack router `rack`; Chassis `chassis`; Small, wired `desktop`; Rail-mount `rail`; Virtual `virtual` |
| Switch | `switch` `sw` | 24-port `rack-24`; Small desktop `desktop`; 48-port `rack-48`; Fibre, 32-port `fibre`; Stack `stack`; Chassis `chassis`; Rail-mount `rail` |
| Firewall | `firewall` `fw` | Brick wall `wall`; Small desktop `desktop`; Rack firewall `rack`; Large, 3U `chassis`; Virtual `virtual` |
| Access point | `ap` `access-point` `accesspoint` `wifi` | Ceiling `ceiling`; Wall plate `wall`; Outdoor `outdoor`; Outside aerials `omni`; Directional panel `sector`; Mesh unit `mesh` |
| Server | `server` `srv` | Rack servers `group`; Tower `tower`; 1U `rack-1u`; 2U `rack-2u`; GPU, 4U `gpu`; Blade chassis `blade`; Mini `mini` |
| Cloud | `cloud` | Cloud `cloud`; Internet `internet`; Private cloud `private` |
| Desktop | `pc` `host` `endpoint` `end-user` `user` `client` | Screen and keys `desktop`; With a tower `tower`; All-in-one `all-in-one`; Two screens `two-screens`; Thin client `thin` |
| Device | `node` `generic` `device` | Box `box`; Rack unit `rack`; Wall box `wall` |

## Network

| Type | In NexText | Looks |
| --- | --- | --- |
| Wireless controller | `wlc` `wireless-controller` | Rack controller `rack`; Small desktop `desktop`; Virtual `virtual` |
| Load balancer | `lb` `load-balancer` `loadbalancer` | Classic `appliance`; Rack unit `rack`; Virtual `virtual` |
| Modem | `modem` `cpe` | Upright `upright`; Flat box `flat`; USB stick `stick` |
| Internet provider | `isp` `wan` `internet` | Radio tower `tower`; Exchange `exchange`; Street cabinet `cabinet` |
| SD-WAN edge | `sdwan` `sdwan-edge` `sd-wan` | Small desktop `desktop`; Rack unit `rack`; Virtual `virtual` |
| Cellular router | `cellular` `cellular-router` `lte` | Desktop `desktop`; Vehicle or machine `rugged`; Outdoor `outdoor` |
| Media converter | `media-converter` `converter` | Small box `box`; Rail-mount `rail`; Chassis `chassis` |
| PoE injector | `poe` `poe-injector` | Single port `single`; Midspan, 1U `rack` |
| Network tap | `tap` `network-tap` | Inline tap `inline`; Packet broker `rack` |
| KVM switch | `kvm` `kvm-switch` | Desktop `desktop`; Console drawer `drawer` |
| Time server | `ntp` `time-server` | Rack unit `rack`; With an aerial `aerial` |
| Phone system | `pbx` `phone-system` | Rack unit `rack`; Wall box `wall` |

## Security

| Type | In NexText | Looks |
| --- | --- | --- |
| Intrusion detection | `ids` `ips` | Appliance `appliance`; Virtual `virtual` |
| Network access control | `nac` | Appliance `appliance`; Virtual `virtual` |
| Web app firewall | `waf` | Appliance `appliance`; Virtual `virtual` |
| Proxy | `proxy` | One look |

## Compute and storage

| Type | In NexText | Looks |
| --- | --- | --- |
| Virtual machine | `vm` | One machine `single`; Virtual desktop `desktop`; Several machines `group` |
| Container | `container` `docker` | One container `single`; Several containers `group` |
| Storage | `storage` `san` | Storage shelf `shelf`; Flash array, 2U `flash`; Top-loading, 4U `top-loading`; Tape library `tape`; Storage cabinet `cabinet` |
| NAS | `nas` | Four bays `four-bay`; Two bays `two-bay`; Eight bays `eight-bay`; Rack, 1U `rack` |

## Endpoints

| Type | In NexText | Looks |
| --- | --- | --- |
| Laptop | `laptop` `notebook` | Laptop `laptop`; Two-in-one `convertible`; Rugged `rugged`; In a dock `docked` |
| Mobile | `mobile` `smartphone` `tablet` | Phone `phone`; Tablet `tablet`; Handheld scanner `scanner` |
| IP phone | `phone` `ip-phone` `voip` | Desk phone `desk`; Conference phone `conference`; Cordless `cordless`; Video phone `video` |
| Printer | `printer` | Desktop `desktop`; Office copier `office`; Large format `plotter`; Label printer `label` |
| IoT device | `iot` | Board `board`; Hub `hub`; Smart plug `plug`; Tag or beacon `tag` |
| Camera | `camera` `cam` | Bullet `bullet`; Dome `dome`; Turret `turret`; Pan, tilt, zoom `ptz`; Fisheye `fisheye` |

## Physical

| Type | In NexText | Looks |
| --- | --- | --- |
| Rack | `rack` | Closed cabinet `cabinet`; Open, two posts `two-post`; Open, four posts `four-post`; Wall cabinet `wall` |
| Patch panel | `patch-panel` `patchpanel` `patch` | 24-port copper `copper-24`; 48-port copper `copper-48`; Fibre, 24 LC `fibre`; Angled `angled`; Fibre wall box `wall-box`; Punch-down block `punch-down` |
| UPS | `ups` | Tower `tower`; Rack, 2U `rack`; Desk block `block`; Floor cabinet `cabinet`; Power strip `strip`; Transfer switch `transfer` |

## Carrier and radio

| Type | In NexText | Looks |
| --- | --- | --- |
| ONT | `ont` `onu` | Wall box `wall`; Upright `upright`; Pluggable module `module` |
| OLT | `olt` | Chassis `chassis`; Compact, 1U `rack` |
| DSLAM | `dslam` | Chassis `chassis`; Street cabinet `cabinet` |
| Optical multiplexer | `wdm` `optical-mux` `dwdm` `cwdm` | Chassis `chassis`; Passive `passive` |
| Satellite terminal | `satellite` `satellite-terminal` `vsat` | Dish `dish`; Flat panel `flat`; Dome `radome` |
| Microwave link | `microwave` `microwave-link` | Drum dish `drum`; Flat radio `flat`; Grid dish `grid` |
| Base station | `base-station` `cell-tower` | Mast `mast`; Small cell `small-cell`; Rooftop `rooftop` |

## Shop, sound and screen

| Type | In NexText | Looks |
| --- | --- | --- |
| Point of sale | `pos` `till` | Till `till`; Tablet stand `tablet`; Self-service kiosk `kiosk`; Card terminal `card` |
| Digital sign | `sign` `digital-sign` `signage` | Totem `totem`; Wall screen `wall`; Menu boards `menu` |
| TV | `tv` `television` | One look |
| Conference unit | `conference` `conference-unit` | Video bar `bar`; Screen on a stand `cart`; Table microphone `table` |
| Projector | `projector` | On a table `table`; On the ceiling `ceiling` |
| Set-top box | `set-top-box` `stb` | Box and remote `box`; Streaming stick `stick` |
| Media player | `media-player` `player` | Small box `box`; Rack unit `rack` |
| Speaker | `speaker` | Ceiling `ceiling`; Horn `horn`; Column `column` |
| Video recorder | `nvr` `video-recorder` `dvr` | Desktop `desktop`; Rack unit `rack` |

## Building and industry

| Type | In NexText | Looks |
| --- | --- | --- |
| PLC | `plc` | Modules on a rail `modular`; Compact `compact`; With a screen `panel` |
| Machine | `machine` `robot` | Robot arm `robot`; Machine tool `tool`; Guided vehicle `vehicle` |
| IoT gateway | `iot-gateway` | Box with aerials `desktop`; Rail-mount `rail`; Outdoor `outdoor` |
| Sensor | `sensor` | Temperature `climate`; Motion `motion`; Door contact `contact`; Probe on a lead `probe`; Smoke alarm `smoke` |
| Energy meter | `meter` | Wall meter `wall`; Rail-mount `rail` |
| EV charger | `ev-charger` `charger` | Wall box `wall`; Post `post` |
| Door controller | `door` `door-controller` | Control panel `panel`; Card reader `reader`; Keypad `keypad`; Smart lock `lock` |
| Intercom | `intercom` | Door station `door`; Video door station `video`; Indoor screen `indoor` |

## Home

| Type | In NexText | Looks |
| --- | --- | --- |
| Smart speaker | `smart-speaker` | Round `round`; Tall `tall`; With a screen `display` |
| Thermostat | `thermostat` | Round `round`; Square `square`; Radiator valve `valve` |
| Doorbell | `doorbell` | Slim `slim`; Wide `wide` |
| Light | `light` `lamp` | Bulb `bulb`; Ceiling panel `panel`; Street light `street`; Wall switch `switch` |
| Game console | `game-console` `console` | Upright `upright`; Flat `flat`; Handheld `handheld` |
| Wearable | `wearable` `watch` | Watch `watch`; Band `band`; Headset `headset` |
| Home appliance | `appliance` | Washing machine `washer`; Fridge `fridge`; Robot vacuum `vacuum` |

## Cloud

| Type | In NexText | Looks |
| --- | --- | --- |
| VPC | `vpc` `vnet` | One look |
| Cloud subnet | `cloud-subnet` | One look |
| Internet gateway | `igw` `internet-gateway` | One look |
| NAT gateway | `nat` `nat-gateway` | One look |
| Route table | `route-table` `routetable` | One look |
| Security group | `sg` `security-group` | One look |
| VPN gateway | `vpn` `vpn-gateway` | Tunnel `tunnel`; VPN concentrator `concentrator` |
| Kubernetes | `k8s` `kubernetes` `kube` | One look |
| Managed database | `db` `managed-db` `database` | One database `single`; With replicas `replicas` |
| Object storage | `s3` `object-storage` `bucket` | One look |

## Software and services

| Type | In NexText | Looks |
| --- | --- | --- |
| Web app | `web` `web-app` `website` | One look |
| API gateway | `api` `api-gateway` | One look |
| Serverless function | `serverless` `function` `lambda` | One look |
| Queue | `queue` | One look |
| Message broker | `broker` `message-broker` | One look |
| Cache | `cache` | One look |
| CDN | `cdn` | One look |
| DNS | `dns` | One look |
| Identity provider | `identity` `idp` | One look |
| Secret store | `secrets` `secret-store` `vault` | One look |
| Monitoring | `monitoring` `monitor` | One look |
| Mail server | `mail` `mail-server` `email` | One look |
| Repository | `repo` `repository` `git` | One look |

## Hardware NexMap knows

Search the library for one of these models, or pick it under **Hardware** in the inspector. NexMap then fills in the maker, model, height, ports, power, weight and depth from what the maker publishes.

| Type | Models |
| --- | --- |
| Switch | Cisco Catalyst 9300-24T, Cisco Catalyst 9300-48P, Cisco Nexus 9336C-FX2, Arista 7050SX3-48YC8, Juniper EX4300-48T, Ubiquiti USW-Pro-48, HPE Aruba 6300M 48G, Netgear GS724T |
| Router | Cisco ISR 4331, Cisco ASR 1001-X, Juniper MX204, MikroTik CCR2004-16G |
| Firewall | Palo Alto PA-3220, Fortinet FortiGate 100F, Cisco Firepower 1140, Netgate 6100 (pfSense) |
| Load balancer | F5 BIG-IP i2800 |
| Wireless controller | Cisco Catalyst 9800-40, Cisco Catalyst 9800-L |
| Server | Dell PowerEdge R650, Dell PowerEdge R750, HPE ProLiant DL360 Gen11, HPE ProLiant DL380 Gen11, Supermicro SYS-1029U, Lenovo ThinkSystem SR650, Supermicro SYS-5019D-FN8TP |
| Storage | Synology RS3621xs+, Dell PowerVault ME5024, NetApp FAS2750, Synology RS422+ |
| UPS | APC Smart-UPS SRT 2200, Eaton 5PX 3000, CyberPower OR1500LCDRM1U, CyberPower OR600ERM1U |
| Patch panel | Panduit 24-port Cat6 patch, Panduit 48-port Cat6 patch |

Makers and models are named only so that you can find them. NexMap has nothing to do with these companies.
