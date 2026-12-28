// One concept per line. Each token is a complete form, never a substring.
// The native matcher reads the same literal. Keep delimiters outside the data.
export const lexicon=`
nein no nope لا
ja yes yep jawohl نعم أجل
hallo hello hi مرحبا أهلا
warum why لماذا
wer who
wann when متى
wo where أين

gestern yesterday أمس البارحة
heute today اليوم
morgens vormittag vormittags morning mornings صباح صباحا الصباح
mittag mittags noon midday ظهر الظهر ظهرا
nachmittag nachmittags afternoon afternoons العصر عصرا
abend abends abende abenden evening evenings مساء المساء
nacht nächte nächten nachts night nights ليل الليل ليلا ليالي الليالي ليلة
mitternacht midnight منتصف
sonnenaufgang sunrise dawn فجر الفجر شروق الشروق
sonnenuntergang sunset dusk غروب الغروب
sekunde sekunden ثانية ثوان ثواني الثواني seconds
minuten minutes دقيقة دقائق الدقائق minute
stunde stunden hour hours ساعة ساعات الساعة الساعات
tage tagen day days يوم أيام اليومين يومين يوما tag
woche wochen week weeks أسبوع أسبوعين أسابيع الأسبوع
monat monate monaten month months شهر شهرين أشهر شهور الشهر
jahr jahre jahren jahres year years سنة عام سنوات أعوام سنين عامين سنتين
jahrzehnt jahrzehnte decade decades عقود
jahrhundert jahrhunderts jahrhunderte century centuries قرن قرون
montag montags monday mondays إثنين الإثنين
dienstag dienstags tuesday tuesdays ثلاثاء الثلاثاء
mittwoch mittwochs wednesday wednesdays أربعاء الأربعاء
donnerstag donnerstags thursday thursdays خميس الخميس
freitag freitags friday fridays جمعة الجمعة
samstag samstags sonnabend saturday saturdays سبت السبت
sonntag sonntags sunday sundays الأحد
januar january يناير جانفي
februar february فبراير فيفري
märz maerz مارس
april أبريل أفريل
mai مايو
juni june يونيو جوان
juli july يوليو جويلية
august أغسطس
september سبتمبر
oktober october أكتوبر
november نوفمبر
dezember december ديسمبر
frühling fruehling ربيع الربيع
sommer sommers summer summers صيف الصيف
herbst autumn خريف الخريف
winter winters شتاء الشتاء
weihnachten weihnachtsfest christmas xmas الكريسماس الميلاد
geburtstag geburtstage birthday birthdays ميلاد ميلادي ميلادك ميلاده ميلادها ميلادهم
zukunft future مستقبل المستقبل مستقبلي مستقبلك
vergangenheit past ماضي الماضي ماضيه ماضيك
früh frueh frühzeitig early مبكر مبكرا باكرا
spät spaet verspätet delayed متأخر متأخرة متأخرين متأخرا
plötzlich ploetzlich suddenly فجأة بغتة
sofort umgehend unverzüglich immediately instantly فورا حالا
niemals nie never أبدا مطلقا
immer stets always دائما دوما
manchmal sometimes occasionally أحيانا
zusammen gemeinsam together معا سويا
allein alleine lonely alone وحدي وحدك وحده وحدها بمفردي بمفردك وحيد وحيدة
zuerst firstly أولا
endlich schließlich schliesslich finally eventually أخيرا بالنهاية
schnell schneller hurry quickly fast بسرعة أسرع أسرعي أسرعوا
langsam langsamer slowly ببطء بتمهل
vorsicht vorsichtig aufpassen careful carefully caution احذر احذري حذرا حذر بحذر انتبه انتبهي
danke danken dankeschön dankeschoen thanks شكرا أشكرك نشكرك
entschuldigung entschuldige entschuldigen entschuldigt sorry apologies apologize apologise آسف آسفة أعتذر المعذرة عذرا سامحني سامحيني
willkommen welcome أهلا مرحبا نورت
aufwiedersehen tschüss tschuess goodbye bye farewell وداعا
glückwunsch glückwünsche gratuliere congratulations congrats مبروك تهانينا أهنئك
hilfe helfen helfe hilf hilft helft geholfen halfen help helps helped helping assistance ساعد ساعدني ساعديني ساعدونا ساعده ساعدها ساعدت أساعد أساعدك مساعدتك مساعدة المساعدة النجدة
stopp stoppt stoppen stop stopped stopping haltet توقفي توقف توقفوا توقفنا توقفت قف قفي قفوا
warte warten wartet gewartet wartete wait waits waited waiting انتظر انتظري انتظروا انتظرت انتظرني انتظريني ننتظر انتظاره
loslassen losgelassen release released اتركني اتركيني
schweigen schweig klappe silence silent quiet اصمت اصمتي اصمتوا اخرس اخرسي هدوء الصمت صامت
wahrheit truth حقيقة الحقيقة الحقائق
lüge lügen luegen gelogen lügst lügt lügner lügnerin liar liars lies lying كذبة أكاذيب كذب كذبت كاذب كاذبة تكذب يكذب تكذبين
geheimnis geheimnisse geheimnissen geheim secret secrets سري سر أسرار السر أسرارك أسراري
versprechen verspreche versprochen versprich verspricht promise promises promised أعدك وعد وعدت وعدتك أعدكم
hoffnung hoffe hoffen hoffentlich hope hoped hopefully أمل آمل أتمنى نأمل أرجو
fehler fehlschlag fehlern mistake mistakes error errors خطأ أخطاء خطئي خطؤك غلط غلطة
schuld schuldig guilty guilt blame مذنب مذنبة ذنب ذنبي ذنبك
unschuldig unschuld innocent innocence بريء بريئة براءة
problem probleme problemen trouble problems مشكلة مشاكل مشكلات المشكلة ورطة متاعب
lösung lösungsvorschlag lösungen solution solutions حلول الحل
frage fragen fragte gefragt frag fragst fragt question questions ask asked asking سؤال أسئلة أسأل سألت اسأل اسأله اسألها
antwort antworten antwortete geantwortet answer answers answered reply respond replied جواب إجابة إجابات أجب أجيبي أجبني رد ردي
entscheidung entscheiden entscheide entschieden decision decisions decide decided قرار قراري قرارك قرر قررت قررنا
erinnerung erinnerungen erinnern erinnere erinnerst erinnert remember remembered memory memories أتذكر تتذكر يتذكر تذكرت تذكر تذكري ذكرى ذكريات ذاكرة
vergessen vergiss vergisst vergaß vergass forget forgot forgotten forgetting نسيت نسي أنسى تنسى انس انسي انسوا
verstehen verstehe verstehst versteht verstanden understand understood understanding أفهم فهمت تفهم يفهم أتفهم فهمنا
vertrauen vertraue vertraust vertraut trust trusted أثق تثق نثق ثقة الثقة
glauben glaube glaubst glaubt geglaubt believe believes believed أصدق تصدق صدقني صدقيني يؤمن
zweifel zweifeln doubt doubts شك أشك يشك الشك
klarheit klarer deutlich obvious clear واضح واضحة بوضوح
gespräch gespräche unterhaltung conversation conversations محادثة حديث محادثتنا المحادثة
wörter worte wort words كلمة كلمات كلماتي كلام
sprache sprachen language languages لغة اللغة لغات
übersetzen übersetzung übersetzer translation translate interpreter ترجمة مترجم مترجمة ترجم
wichtig wichtiger wichtige wichtigen wichtiges important importance مهم مهمة مهما هامة هام أهمية
unmöglich unmoeglich impossible مستحيل مستحيلة
gefährlich gefährliche gefährlicher gefährlichen dangerous خطير خطيرة
sicher sicherheit safety safely آمن آمنة أمان بأمان سلامة
glücklich glücklichsein glückliche happy happiness سعيد سعيدة سعداء سعادة بسعادة
traurig traurigkeit traurigsten sad sadness حزين حزينة حزن حزينا
wütend wut sauer zorn angry anger furious غاضب غاضبة غضب أغضبني
angst ängstlich fürchte fürchtest fürchten angsthase fear afraid scared terrified خوف أخاف تخاف خائف خائفة خائفا يخاف خفت
sorge sorgen besorgt worry worried worries قلق قلقة تقلق تقلقي أقلق القلق
mut mutig courage brave شجاع شجاعة جريء
verrückt wahnsinn verrückte verrückter crazy insane madness مجنون مجنونة جنون مجانين جننت
müde erschöpft tired exhausted متعب متعبة مرهق مرهقة
hungrig hunger hungry جائع جائعة جوع جوعان جوعانة
durstig durst thirsty thirst عطشان عطشى ظمأ
überrascht überraschung surprise surprised مفاجأة مفاجئة مندهش مندهشة
schön schöne schönsten hübsch wunderschön beautiful lovely جميل جميلة رائع رائعة
perfekt perfekte perfect perfectly مثالي مثالية تماما
traum träume träumen geträumt dream dreams dreamed dreamt حلم أحلام حلمت أحلم
albtraum albträume nightmare nightmares كابوس كوابيس
lächeln lächle lächelt smile smiled smiling ابتسم يبتسم ابتسامة
lachen lacht lach gelacht laugh laughs laughed laughing اضحك يضحك ضحك ضحكت تضحك
weinen weine weint geweint cry crying cried أبكي تبكي يبكي بكت دموع
liebe lieben geliebt liebst liebt verliebt love loves loved loving أحب أحبك أحبها أحبه يحبه يحبني تحب تحبني يحب حب الحب حبي
hassen hasse hasst gehasst hate hates hated أكره أكرهك أكرهه أكرهها يكره تكره كراهية
vermissen vermisse vermisst missed اشتقت أفتقد أفتقدك أفتقده أفتقدها
kuss küssen küsst geküsst küss kiss kissed kissing قبلة يقبلها أقبلها
umarmen umarmung umarmt hug hugged embrace عناق حضن عانقني
familie familien family families عائلة العائلة عائلتي عائلتك عائلته عائلتها عائلتنا أسرة الأسرة أهلي
eltern elternteil parents الوالدان والديك والديه والديها والداي والداك
mutter mütter mama mutti mother mom mum mothers أمي أمك أمه أمها أمنا والدتي والدتك والدته والدتها ماما
vater väter papa papi father dad daddy fathers أبي أبوك أبوه أبونا والدي والدك والده والدها بابا أب
bruder brüder brother brothers أخ أخي أخوك أخاك أخوه أخوها إخوة إخوان شقيق شقيقي شقيقك
schwester schwestern sister sisters أخت أختي أختك أخته أختها أخوات شقيقة شقيقتي شقيقتك
tochter töchter daughter daughters ابنة ابنتي ابنتك ابنته ابنتها بناتنا
sohn söhne son sons ابن ابني ابنك ابنها أبناء أولادي
kind kinder kindern kindes child children kid kids طفل طفلة أطفال الأطفال طفلي أولاد
babies säugling babys رضيع رضيعة مولود رضع baby
junge jungen bub boys فتى صبي الصبي الفتى فتيان ولد الأولاد
mädchen girl girls فتاة بنت الفتاة البنت بنات فتيات
mann männer männern men رجل الرجل رجال الرجال رجلا
frau frauen woman women امرأة نساء النساء سيدة
ehemann gatte husband husbands زوج زوجي زوجك زوجها
ehefrau gattin wife wives زوجة زوجتي زوجتك زوجته
ehe geheiratet heirat heiraten heirate heiratet verheiratet marriage married marry زواج الزواج تزوج تزوجت تزوجنا متزوج متزوجة
hochzeit hochzeiten wedding weddings زفاف عرس زفافي زفافك
verlobte verlobter verlobt fiance fiancee fiancé fiancée engaged خطيبي خطيبتي خطيبته مخطوب مخطوبة
scheidung geschieden divorce divorced طلاق الطلاق مطلق مطلقة
freund freunde freunden freundin freundinnen freundschaft friend friends friendship boyfriend girlfriend صديق صديقة صديقي صديقتي صديقك صديقته صديقه أصدقاء أصدقائي صداقة حبيبي حبيبتي
nachbar nachbarn nachbarin neighbor neighbour neighbors neighbours جار جارة جيران جاري جارتنا الجيران
onkel uncle uncles عمي عمك عمه خالي خالك خاله
tante aunt aunts عمتي عمتك عمته خالتي خالتك خالته
oma großmutter grossmutter grandma granny grandmother جدتي جدتك جدته
opa großvater grossvater grandpa grandfather جدي جدك
enkel enkelin grandchild grandson granddaughter حفيد حفيدة حفيدي حفيدتي
gast gäste gästen guest guests ضيف ضيفة ضيوف الضيوف
fremder fremde fremden stranger strangers غريب غريبة غرباء الغرباء
name namen heißt heissen heißen heisse heiße named names اسم اسمي اسمك اسمه اسمها أسماء
alter alt ältere älter ältesten older elderly عمر عمري عمرك عمره عمرها العمر عجوز age
leben lebt lebe lebte lebendig life alive lives living حياة الحياة حياتي حياتك حياته حياتها حي حية أعيش نعيش يعيش
sterben stirbt starb gestorben tot tote toten tod dead death died dying موت الموت مات ماتت توفي توفيت أموت تموت يموت ميت ميتة موتي موته
beerdigung begräbnis funeral burial جنازة دفن الجنازة
friedhof friedhöfe cemetery graveyard مقبرة المقبرة مقابر
grab gräber graves قبر القبر قبره
verlieren verlor verloren verliert lost losing lose loses خسر خسرت خسرنا خسروا أخسر نخسر خسارة فقد فقدت فقدنا أضعت ضاع
gewonnen gewinnen gewinnt gewann sieg win won winning victory فاز فازت فزت فزنا الفوز ربح ربحت
geld geldes bargeld money cash مال المال نقود النقود أموال أموالي مالي أمواله أموالنا
euro euros يورو يوروهات
dollar dollars دولار دولارا دولارات
pfund pounds جنيه جنيها جنيهات
franken francs franc فرنك فرنكات
dinar dinars دينار دينارا دنانير
dirham dirhams درهم دراهم
cent cents سنت سنتات
rubel rubles roubles روبل روبلات
million millionen millions مليون مليونين ملايين
milliarde milliarden billion billions مليار مليارات
tausend tausende thousand thousands ألف آلاف ألفين
hundert hunderte hundred hundreds مائة مئة مئات
preis preise kosten price prices cost costs ثمن سعر السعر تكلفة يكلف
teuer teure teuren teuerste expensive غالي غال غالية مكلف باهظ
billig günstiger günstig cheap inexpensive رخيص رخيصة زهيد
kostenlos gratis umsonst مجانا مجاني مجانية
reich reiche reiches rich wealthy غنية أثرياء ثري
armut poverty poor فقير فقيرة فقراء فقر
gehalt lohn salary wages راتب راتبي أجر أجور
schulden debt debts دين ديون ديوني
bezahlen bezahlt bezahle zahlte zahlen pay paid paying أدفع دفع دفعت تدفع يدفع سيدفع
kaufen kaufe kaufst gekauft kaufte buy bought buying اشترى اشترت اشتريت اشتري أشتري نشتري شراء
verkaufen verkauft verkauf verkaufte sell sold selling باع بعت يبيع بيع للبيع
rechnung rechnungen invoice bills فاتورة الفاتورة حساب الحساب
konto konten account accounts حسابي حسابك حسابه حسابات
kreditkarte kreditkarten بطاقة بطاقتي creditcard
bank banken bankkonto banks مصرف بنك البنك المصرف بنوك
arbeit arbeiten arbeite arbeitest arbeitet gearbeitet job jobs work works working عمل العمل عملي عملك عمله وظيفة وظيفتي يعمل أعمل تعمل نعمل اشتغل
firma firmen unternehmen company companies corporation شركة شركات الشركة شركتنا
geschäft geschäfte laden shop store shops stores business متجر المتجر محل المحل تجارة أعمال
markt märkte market markets سوق السوق أسواق
büro büros buero office offices مكتب مكتبي مكتبك مكاتب المكتب
chef chefin boss manager مدير رئيس مديري رئيسي المدير مسؤول
kollege kollegen kollegin colleague coworker colleagues زميل زميلة زميلي زملاء
kunde kunden kundin client clients customer customers عميل زبون زبائن عملاء
treffen traf getroffen besprechung sitzung meeting meetings meet لقاء اجتماع الاجتماع موعد مقابلة التقيت قابلت نلتقي نتقابل
termin termine appointment appointments مواعيد موعدي الموعد
vertrag verträge contract contracts عقدا التعاقد اتفاقية عقد
dokument dokumente dokumenten document documents papers وثيقة وثائق مستند مستندات أوراق
unterschrift unterschreiben unterschrieben signature signed signing توقيع يوقع التوقيع
plan pläne planen geplant plans planned planning خطة الخطة خطط خطتي خطتك
angebot anbieten angeboten offered offers اقتراح أعرض
projekt projekte project projects مشروع مشاريع المشروع
auftrag mission aufträge missions تكليف المهمة مهمتنا
urlaub ferien vacation holiday holidays إجازة عطلة الإجازة العطلة
pause pausen breaktime استراحة راحة
ruhen ausruhen ausgeruht resting أرتاح يستريح استرح
schule schulen school schools مدرسة المدرسة مدارس مدرستي
universität uni hochschule college university universities جامعة الجامعة جامعات كلية
lehrer lehrerin lehrern teacher teachers معلم معلمة مدرس أستاذ أستاذة أساتذة
schüler schülerin student studenten studentin students pupils طالب طالبة طلاب تلميذ تلاميذ
unterricht kurs lesson lessons classes حصة درس دروس صف
prüfung prüfungen test exam exams tests اختبار امتحان الامتحان اختبارات
lernen gelernt studieren studiert study studied learn learned learning تعلم تعلمت أدرس أتعلم دراسة
buch bücher büchern book books كتاب الكتاب كتب كتابي
lesen lese liest gelesen las read reads reading أقرأ اقرأ تقرأ يقرأ قرأت قراءة
schreiben schreib geschrieben schreibt write writing wrote written أكتب اكتب تكتب يكتب كتبت كتابة
brief briefe letter letters رسالة رسائل الرسالة خطاب
nachricht nachrichten message messages news أخبار خبر نبأ أنباء
email emails بريد إيميل
zeitung zeitungen newspaper newspapers صحيفة الصحيفة جريدة صحف
geschichte geschichten story stories history قصة القصة قصتي حكاية تاريخ
bild bilder bildern foto fotos picture pictures photo photos photograph photographs صورة الصورة صور صوري صورتك صورته
kamera kameras camera cameras كاميرا الكاميرا كاميرات
video videos footage clip فيديو الفيديو مقطع لقطات
film filme filmen kino movie movies cinema films فيلم أفلام سينما السينما الفيلم
musik music musical موسيقى الموسيقى
lieder song songs أغنية الأغنية أغاني
singen singt gesungen sing singing sang يغني أغني تغني غناء أغنيات
tanz tanzen getanzt dance dancing danced رقص يرقص نرقص رقصت
spiel spiele spielen gespielt spielt games play playing played لعبة ألعاب ألعب يلعب نلعب اللعب
fußball fussball soccer football الكرة كورة
mannschaft teams فريق الفريق فريقي فريقنا
wettkampf race racing سباق السباق
gewinner sieger winner winners الفائز فائز
party feier feiern gefeiert parties celebration celebrate حفلة حفل الحفلة احتفال يحتفل
geschenk geschenke gifts هدية هدايا الهدية presents
blume blumen flower flowers زهرة زهور ورود
telefon handy mobiltelefon phone phones cellphone mobile هاتف الهاتف هاتفي هاتفك هاتفه جوال الجوال
anrufen anruf anrufe angerufen ruf rufe ruft call called calling calls اتصل اتصلي اتصلت اتصلوا اتصال مكالمة المكالمة أتصل يتصل
nummer nummern numbers number رقم الرقم أرقام رقمي رقمك رقمه
computer laptop rechner computers laptops حاسوب الحاسوب كمبيوتر الكمبيوتر حاسوبي
internet online netz network إنترنت الإنترنت شبكة الشبكة
passwort passwörter password passwords رمز الرمز شيفرة
datei dateien file files ملف ملفات الملف
daten informationen data information info معلومات المعلومات بيانات البيانات
bildschirm screen screens شاشة الشاشة
gerät geräte device devices جهاز الجهاز أجهزة
maschine maschinen machine machines آلة آلات الآلة
strom elektrizität electricity electric كهرباء الكهرباء كهربائي
batterie batterien akku battery batteries بطارية البطارية
knopf taste button buttons زر الزر أزرار
auto autos wagen fahrzeug fahrzeuge car cars vehicle vehicles automobile سيارة السيارة سيارتي سيارتك سيارته سيارات مركبة
fahren fahre fährt fährst fuhr gefahren drive drove driving driven أقود تقود يقود قيادة قدت
fahrer fahrerin driver drivers سائق السائق سائقين
taxi taxis cab cabs تاكسي أجرة
bus busse buses حافلة الحافلة حافلات باص
zug züge train trains قطار القطار قطارات
bahnhof bahnhofs station stations محطة المحطة
flugzeug flugzeuge plane airplane planes aircraft طائرة الطائرة طائرات
flug flüge fliegen fliegt geflogen flight flights fly flying flew طيران رحلة رحلات يطير
flughafen flughäfen airport airports مطار المطار مطارات
schiff schiffe ship ships سفينة السفينة سفن
boot boote boat boats قارب القارب قوارب مركب
fahrrad fahrräder bicycle bike bikes دراجة الدراجة دراجتي
motorrad motorräder motorcycle motorbike النارية
straße strasse straßen strassen street streets road roads شارع الشارع طريق الطريق شوارع طرق
brücke brücken bridge bridges جسر الجسر جسور
kreuzung intersection crossroads تقاطع التقاطع
verkehr traffic مرور المرور ازدحام
parkplatz parking garage مرآب موقف الموقف
reifen tires tyres tire tyre إطارات إطار
benzin gasoline petrol fuel بنزين وقود الوقود
unfall unfälle crash accident accidents حادث الحادث حوادث اصطدام
ticket tickets fahrkarte fahrkarten تذكرة التذكرة تذاكر
reise reisen gereist trip trips travel traveling travelling سافر أسافر نسافر سافرت سفر السفر الرحلة
koffer gepäck suitcase luggage baggage حقيبة حقائب أمتعة حقيبتي
reisepass passport passports جواز جوازي جوازات
grenze grenzen border borders حدود الحدود
hotel hotels فندق الفندق فنادق
zimmer räume raum room rooms غرفة الغرفة غرف غرفتي غرفتك غرفته
haus häuser häusern house houses منزل المنزل منزلي منزلك منزله البيت بيتي بيتك بيته بيوت
zuhause heim home homes بالبيت بالمنزل للمنزل للبيت
wohnung wohnungen apartment apartments شقة الشقة شقتي شقتك شقته
gebäude building buildings مبنى المبنى بناية مبان
tür türgriff türen door doors باب الباب أبواب
fenster window windows نافذة النافذة نوافذ شباك
schlüssel keys key مفتاح المفتاح مفاتيح مفاتيحي
treppe treppen stairs staircase steps سلم السلم درج الدرج
aufzug fahrstuhl lift elevator مصعد المصعد
dach dächer roof roofs سطح السطح سقف
keller basement cellar قبو القبو
garten gärten garden gardens حديقة الحديقة
küche kitchen kitchens مطبخ المطبخ
badezimmer toilette bad bathroom toilet restroom حمام الحمام مرحاض
bett betten bed beds سرير السرير فراش فراشي
stuhl stühle chair chairs كرسي الكرسي كراسي
tisch tische table tables طاولة الطاولة مائدة
sofa couch أريكة الأريكة
licht lichter light lights ضوء الضوء النور أضواء
lampe lampen lamp lamps مصباح المصباح
spiegel mirror mirrors مرآة
wand wände mauer wall walls حائط جدار الجدار جدران
boden fußboden floor ground أرضية الأرضية
tasche taschen bag bags pocket pockets كيس أكياس جيب جيبي
kleidung klamotten clothes clothing ملابس الملابس ملابسي ملابسك ثياب
schuhe schuh shoes shoe حذاء الحذاء أحذية حذائي
jacke mantel coat jacket jackets معطف سترة معطفي
hemd hemden shirt shirts قميص القميص قميصي
kleid kleider dress dresses فستان الفستان فستاني
ring ringe خاتم الخاتم خاتمي
brille glasses spectacles نظارة نظارات نظارتي
berlin berliner برلين ببرلين لبرلين
hamburg هامبورغ هامبورج هامبورك
münchen muenchen munich ميونيخ ميونخ
köln koeln cologne كولونيا كولن
frankfurt فرانكفورت
heidelberg هايدلبرغ هايدلبرج هايدلبيرغ
stuttgart شتوتغارت شتوتجارت
düsseldorf duesseldorf دوسلدورف
leipzig لايبزيغ لايبزغ
dresden دريسدن
dortmund دورتموند
bremen بريمن
hannover hanover هانوفر
wien vienna فيينا
zürich zuerich zurich زيورخ
genf geneva جنيف
london londons لندن بلندن
manchester مانشستر
liverpool ليفربول
dublin دبلن
paris باريس بباريس
lyon ليون
marseille مرسيليا مارسيليا
brüssel bruessel brussels بروكسل
amsterdam أمستردام
rotterdam روتردام
madrid مدريد
barcelona برشلونة
lissabon lisbon لشبونة
rom rome روما
mailand milan ميلانو
venedig venice فينيسيا
neapel naples نابولي
florenz florence فلورنسا
athen athens أثينا
istanbul إسطنبول استنبول
ankara أنقرة
warschau warsaw وارسو
krakau krakow كراكوف
budapest بودابست
prag prague براغ
kopenhagen copenhagen كوبنهاغن كوبنهاجن
stockholm ستوكهولم
oslo أوسلو
helsinki هلسنكي
moskau moscow موسكو
kiew kyiv kiev كييف
peking beijing بكين
shanghai شنغهاي شنغهاى
tokio tokyo طوكيو
seoul سيول
bangkok بانكوك
singapur singapore سنغافورة
mumbai bombay مومباي بومباي
delhi دلهي
sydney سيدني
melbourne ملبورن
york نيويورك يورك
angeles أنجلوس أنجليس أنجلس
chicago شيكاغو شيكاجو
boston بوسطن
miami ميامي
vegas فيغاس فيجاس
francisco فرانسيسكو
seattle سياتل
washington واشنطن
texas تكساس
kalifornien california كاليفورنيا
florida فلوريدا
toronto تورنتو
montreal montréal مونتريال
kairo cairo القاهرة بالقاهرة
alexandria الإسكندرية
algier algiers
oran وهران
konstantine constantine قسنطينة
casablanca كازابلانكا
marrakesch marrakech marrakesh مراكش
beirut بيروت
damaskus damascus دمشق
bagdad baghdad بغداد
dubai دبي
riyadh riad الرياض
jerusalem القدس
mekka mecca مكة
teheran tehran طهران
deutschland deutsch deutschen deutscher deutsche germany german germans ألمانيا ألماني ألمانية الألمان الألمانية بألمانيا deutschlands
österreich oesterreich austria austrian النمسا نمساوي
schweiz schweizer switzerland swiss سويسرا سويسري
frankreich französisch franzose france french فرنسا الفرنسية فرنسي فرنسية
spanien spanisch spanier spain spanish إسبانيا إسباني إسبانية
italien italienisch italiener italy italian إيطاليا إيطالي إيطالية
england englisch engländer english إنجلترا إنجليزي الإنجليزية إنجليزية
großbritannien grossbritannien britain british بريطانيا بريطاني البريطانية
irland ireland irish أيرلندا إيرلندا
schottland scotland scottish إسكتلندا اسكتلندا
polen polnisch poland polish بولندا بولندي بولندية
russland russisch russia russian russians روسيا روسي الروسية روس الروس
ukraine ukrainian أوكرانيا أوكراني
türkei türken türkisch turkish تركيا تركي تركية
griechenland greece greek اليونان يوناني
niederlande holland netherlands dutch هولندا هولندي
belgien belgium belgian بلجيكا بلجيكي
schweden sweden swedish السويد سويدي
norwegen norway norwegian النرويج نرويجي
amerika usa america american americans amerikaner amerikanisch أمريكا الأميركية الأمريكي أمريكي أمريكية الأمريكان
kanada canada canadian كندا كندي
mexiko mexico mexican المكسيك مكسيكي
brasilien brazil brasil brazilian البرازيل برازيلي
argentinien argentina الأرجنتين
australien australia australian أستراليا أسترالي
indien india indian الهند هندي هندية
china chinesisch chinese الصين صيني صينية
japan japanisch japanese اليابان يابانية
korea korean كوريا كوري
ägypten aegypten egypt egyptian مصر مصري مصرية
algerien algeria algerian الجزائر جزائري جزائرية
marokko morocco moroccan المغرب مغربي مغربية
tunesien tunisia tunisian تونس تونسي تونسية
libanon lebanon lebanese لبنان لبناني
syrien syria syrian سوريا سوري سورية
irak iraq iraqi العراق عراقي
iran iranian إيران إيراني
palästina palestine palestinian فلسطين فلسطيني
israel israeli إسرائيل إسرائيلي
jordanien الأردن
arabisch arabic arab العرب عربي العربية عربية
europa europe european أوروبا أوروبي
asien asia asian آسيا آسيوي
afrika africa african أفريقيا إفريقي
michael mike mikey مايكل مايكي مايك ميخائيل
john johnny jonathan جون جوني جوناثان
david dave ديفيد دايفيد ديف داود
james jim jimmy جيمس جيم جيمي
robert bob bobby روبرت بوب بوبي
thomas tom tommy توماس توم تومي
william billy ويليام وليام بيلي
richard rick ريتشارد ريك
joseph joey joe جوزيف جوي
daniel danny دانيال دانييل داني
alexander alex ألكسندر ألكساندر أليكس ألكس
nicholas nick نيكولاس نيك
peter pete بيتر
paul باول
jack jackson جاك جاكسون
george جورج
harry هاري
henry هنري
charles charlie تشارلز تشارلي شارلي
edward eddie إدوارد
samuel sam سامويل صموئيل
adam آدم
benjamin بنجامين بنيامين
oliver أوليفر
lucas lukas luke لوكاس لوك
kevin كيفن كيفين
chris christopher كريس كريستوفر
steven steve ستيف ستيفن
andrew andy أندرو أندي
martin مارتن مارتين
frank فرانك
max maximilian ماكس ماكسيميليان
hans هانز هانس
klaus كلاوس
stefan stephan شتيفان ستيفان
wolfgang فولفغانغ
anna anne آنا آني
emma إيما
julia julie جوليا جولي
sarah sara سارة سارا
sophie sofia sophia صوفي صوفيا
maria mary ماريا ماري مريم
lisa ليزا
laura لورا
jennifer jenny جنيفر جيني
elizabeth liz إليزابيث ليز
kate katie كيت كيتي
rachel راشيل ريتشل
emily إميلي
jessica jess جيسيكا جيس
linda ليندا
helen helena هيلين هيلينا
susan susanne سوزان
mohammed muhammad mohamed محمد
ahmed ahmad أحمد
youssef yusuf يوسف
fatima fatma فاطمة
ibrahim abraham إبراهيم
aisha ayesha عائشة
nato الناتو
google غوغل جوجل قوقل
facebook فيسبوك
whatsapp واتساب
instagram إنستغرام انستجرام
youtube يوتيوب
netflix نتفليكس
wasser water مياه ماء الماء المياه
kaffee coffee قهوة القهوة قهوتي
tee tea شاي الشاي
milch milk حليب الحليب
wein wine نبيذ النبيذ
bier beer beers بيرة جعة الجعة
flasche flaschen bottle bottles زجاجة زجاجات قارورة
trinken getrunken trinkt trinke drink drinking drank drinks اشرب أشرب شرب شربت يشرب
essen gegessen isst aß food eat eating ate eaten طعام أكل أكلت نأكل تأكل يأكل الطعام
frühstück breakfast فطور الإفطار إفطار
mittagessen lunch غداء الغداء
abendessen dinner supper عشاء العشاء
restaurant restaurants مطعم المطعم مطاعم
brot bread خبز الخبز
fleisch meat لحم اللحم
hähnchen huhn chicken دجاج دجاجة الدجاج
fisch fische fish سمك السمك أسماك
käse cheese جبن الجبن
obst fruit fruits فواكه فاكهة
apfel äpfel apple apples تفاح تفاحة التفاح
eier eggs بيض البيض
zucker sugar سكر السكر
kuchen cake cakes كعكة الكعكة
pizza بيتزا البيتزا
schokolade chocolate شوكولاتة الشوكولاتة
messer knife knives سكين السكين سكاكين
polizei polizist polizisten polizistin police policeman cops cop شرطة الشرطة شرطي ضابط ضباط
detektiv kommissar detective detectives محقق المحقق محققة مفتش
verbrechen straftat crime crimes criminal criminals جريمة الجريمة جرائم مجرم مجرمين
mord ermordet murder murders murdered اغتيال مقتل
mörder mörderin killer murderer killers قاتل القاتل قاتلة
töten töte getötet tötest kill killed killing يقتل تقتل قتل قتلت قتله قتلها أقتل قتلوه
opfer victim victims ضحية الضحية ضحايا
verdächtig verdächtiger suspect suspects suspicious مشبوه مشتبه مريب
zeuge zeugen zeugin witness witnesses شاهد شهود الشهود
beweis beweise beweisen evidence proof prove دليل أدلة الدليل برهان
spur spuren clue clues trace traces أثر آثار
fingerabdruck fingerabdrücke fingerprint fingerprints بصمة بصمات
ermittlung ermittlungen untersuchen investigation investigate تحقيق التحقيق تحقيقات
verhaftet festgenommen festnahme arrest arrested detention اعتقال اعتقل القبض اعتقلت
gefängnis knast prison jail سجن السجن بالسجن سجين
anwalt anwältin rechtsanwalt lawyer attorney lawyers محام محامي محامية المحامي
gericht gerichtssaal court courtroom محكمة المحكمة
richter richterin judge قاض قاضي القاضي
gesetz gesetze law laws قانون القانون قوانين
waffe waffen gun guns weapons weapon سلاح السلاح مسدس أسلحة مسدسي سلاحي
gewehr gewehre rifle rifles بندقية بنادق
kugel kugeln bullet bullets رصاصة رصاص الرصاص
schießen geschossen schuss schüsse schießt shoot shooting shots إطلاق أطلقوا أطلق رصاصات
bombe bomben bomb bombs قنبلة القنبلة قنابل
explosion explosionen explodiert blast explosions انفجار انفجرت انفجر
krieg kriege warzone wars حرب الحرب حروب
soldat soldaten soldier soldiers جندي جنود الجنود
armee militär army military جيش الجيش قوات
feind feinde enemy enemies عدو العدو أعداء
gefahr danger خطر الخطر
notfall notfälle emergency emergencies طارئ طوارئ الطوارئ
krankenhaus klinik krankenhäuser hospital hospitals clinic مستشفى المستشفى للمستشفى
krankenwagen rettungswagen ambulance ambulances إسعاف الإسعاف
arzt ärztin ärzte doktor doctor doctors physician طبيب الطبيب طبيبة دكتور دكتورة أطباء
krankenschwester pfleger nurse nurses ممرضة ممرض ممرضات
patient patienten patientin patients المرضى مريضة المريض
krank krankheit krankheiten sick illness disease مريض مرض المرض أمراض
schmerz schmerzen schmerzt schmerzhaft pain painful hurts hurt ألم الألم آلام مؤلم يؤلمني
blut blutet bluten blood bleeding الدم دم ينزف نزيف
wunde wunden verletzt verletzung injury injured wounded wound wounds مصاب مصابة إصابة جرح جروح جريح
operation operiert surgery surgeon عملية العملية جراحة جراح
behandlung behandlungsmethode treatment علاج العلاج معالجة
medikamente medikament medizin medicine drugs medication دواء أدوية الدواء الأدوية
tabletten pills tablets حبوب الحبوب أقراص
herz herzen heart hearts قلب قلبي قلبك قلبه القلب
kopf köpfe head heads رأس الرأس رأسي رأسك رأسه
augen auge eyes eye عين عيون عيني عينيك عينيه العين
gesicht gesichter face faces وجه الوجه وجهي وجهك وجهه
mund mouth فم فمي فمك فمه
zahn zähne teeth tooth سن أسنان أسناني
haar haare hair شعر الشعر شعري شعرك
ohren ohr ears ear أذن أذني آذان
hände händen hands يد يدي يدك يده يديك أيدي اليد
bein beine legs leg ساق ساقي ساقه
fuß fuss füße füsse feet foot قدم قدمي قدمك القدم
körper body bodies جسم جسد الجسم الجسد
gehirn brain brains دماغ الدماغ مخ
atmen atme atmet atem breathe breathing breath تنفس أتنفس يتنفس التنفس
retten gerettet rette rescue rescued saves saved أنقذ أنقذت أنقذني إنقاذ
schlafen schläft geschlafen sleep sleeping slept asleep نوم النوم نائم نائمة أنام نام نمت
aufwachen aufgewacht wach wake awake woke استيقظ استيقظت مستيقظ مستيقظة
schwanger schwangerschaft pregnant pregnancy حامل الحمل
krebs cancer سرطان السرطان
fieber fever حمى الحمى
feuer brand fire flames نار النار حريق الحريق
rauch rauchen raucht smoke smoking دخان الدخان تدخين يدخن
regen regnet rain raining مطر المطر تمطر
schnee schneit snow snowing ثلج الثلج ثلوج
sonne sonnenlicht sun sunshine شمس الشمس
mond moon قمر القمر
himmel sky heaven سماء السماء
sterne stern stars star نجمة نجم نجوم النجوم
erde earth world welt العالم عالم الأرض
meer ozean sea ocean بحر البحر محيط المحيط
strand beach shore شاطئ الشاطئ
insel island islands جزيرة الجزيرة
fluss flüsse river rivers نهر النهر
berg berge mountain mountains جبل الجبل جبال
wald wälder forest woods غابة الغابة
baum bäume tree trees شجرة أشجار
hund hunde dog dogs كلب كلبي كلبك الكلب كلاب
katze katzen cat cats قطة قطتي القط القطة قطط
pferd pferde horse horses حصان الحصان خيل
vogel vögel bird birds عصفور طائر طيور
stadt städte city cities town towns مدينة المدينة مدينتي مدن
dorf dörfer village villages قرية القرية قرى
kirche kirchen church churches كنيسة الكنيسة كنائس
moschee moscheen mosque mosques مسجد المسجد مساجد
museum museen museums متحف المتحف متاحف
theater theatre مسرح المسرح
bibliothek bücherei library libraries مكتبة المكتبة
links linke linken linksherum leftward يسار اليسار يسارا
rechts rechte rechten rechtsherum rightward يمين اليمين يمينا
norden nördlich north northern شمال الشمال
süden südlich south southern جنوب الجنوب
westen westlich west western غرب الغرب
osten östlich east eastern شرق الشرق
kilometer kilometers kilometres كيلومتر كيلومترات
meter meters metres متر أمتار
kilogramm kilo kilograms kilos كيلو كيلوغرام
rot rote roter roten rotes red أحمر حمراء الأحمر
blau blaue blauer blauen blaues blue أزرق زرقاء الأزرق
grün grüne grünen green أخضر خضراء الأخضر
gelb gelbe gelben yellow أصفر صفراء الأصفر
schwarz schwarze schwarzen black أسود سوداء الأسود
weiße weisse weißen weissen weißes white أبيض بيضاء الأبيض
laufen läuft lauf rennen rannte running ran اركض اركضي نركض يركض ركضت
fliehen flucht geflohen escape escaped flee هرب هربت فرار هروب
suchen suche gesucht sucht looking searching search يبحث أبحث تبحث نبحث بحث
finden finde findest gefunden found finding finds وجدت وجد أجد نجد يعثر العثور
öffnen öffne geöffnet opens opened opening افتح افتحي يفتح فتحت مفتوح
schließen schliessen geschlossen closed closing أغلق أغلقت مغلق
schicken schicke geschickt senden sent send sending أرسل أرسلت أرسله أرسلها
zurückkommen zurückgekehrt zurückgekommen zurückkehren return returned returning عودة العودة عدت عاد عادت ارجع عودي
besuch besuchen besucht visit visited visiting زيارة زار زرت يزور
vergiften giftig poison poisoned سم مسموم السم
verstecken versteckt verstecke hiding hidden hide اختبأ مختبئ اختبئ أخفى أخفيت
stehlen stahl gestohlen steal stole stolen سرق سرقت سرقة مسروق
bezirk district منطقة المنطقة
könig könige king kings ملك الملك ملوك
königin queen queens ملكة الملكة
präsident präsidentin president الرئيس
prinz prince أمير الأمير
prinzessin princess أميرة الأميرة
gott götter god gods الله الرب إلهي
hölle inferno جحيم الجحيم
teufel devil satan شيطان الشيطان
`;
