// Builds the guides: public/uses.html, one page for each use in public/uses, and guide.html, which is printed as the PDF.
// Run: node landing/uses/make.mjs <folder with raw, made, raw2, made2, view, menu>
// Every name, number and amount in the pictures is invented. The files are what Blink really made.
import fs from 'node:fs';import path from 'node:path';
const from=process.argv[2],pub=path.join(import.meta.dirname,'../public'),out=pub+'/uses';
if(!from||!fs.existsSync(path.join(from,'menu')))throw new Error('Name the folder with the source pictures first. Nothing was changed.');
fs.rmSync(out,{recursive:true,force:true});fs.mkdirSync(out,{recursive:true});
const SITE='https://blink.wedevit.in';
const size=f=>{const n=fs.statSync(out+'/'+f).size;return n<1e6?Math.ceil(n/1000)+' KB':(n/1e6).toFixed(1)+' MB'};
const take=(src,name)=>{fs.copyFileSync(path.join(from,src),out+'/'+name);return name};
const A='made/Blink_2026-12-28_14-05-0',B='made2/Blink_2026-12-28_14-06-0';
const logs=['try.log','try2.log'].map(n=>fs.readFileSync(path.join(from,n),'utf8').replace(/\r/g,''));
// What Blink copied or said, straight from its own log.
const did=(task,file,log=0)=>{const b=logs[log].split('\n== ').find(b=>b.startsWith(task+' ["Blink_')&&b.split('"]')[0].endsWith(file)).split('\n');return {said:b[1],copied:b.slice(3).join('\n').replace(/\n+$/,'')}};
const dims=f=>{const b=fs.readFileSync(out+'/'+f);if(b[0]===137)return [b.readUInt32BE(16),b.readUInt32BE(20)];for(let i=2;i<b.length;){const m=b[i+1],l=b.readUInt16BE(i+2);if(m>=0xc0&&m<=0xc3)return [b.readUInt16BE(i+7),b.readUInt16BE(i+5)];i+=2+l}};
const pic=(f,alt,tall)=>{const [w,h]=dims(f);return `<div class="pic${tall?' tall':''}"${tall?' tabindex="0" role="group" aria-label="Scroll to see the whole picture"':''}><img src="/uses/${f}" width="${w}" height="${h}" alt="${alt}" loading="lazy"></div>`};
const text=t=>`<div class="copied"><p>${t}</p></div>`;
const esc=t=>t.replace(/&/g,'&amp;').replace(/</g,'&lt;');
const rows=did('Table','1 table').copied.split('\n').map(r=>r.split('\t'));
const cells=`<div class="cells"><table>${rows.map(r=>`<tr>${r.map(c=>`<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</table></div>`;
const raw={};
for(const [k,n] of Object.entries({table:'1 table',payment:'3 payment',chat:'4 chat',id:'5 id card',before:'6 before',after:'7 after',long:'8 long'}))raw[k]=take(`raw/${n}.png`,k+'.png');
for(const [k,n] of Object.entries({plans:'1 plans before',plans2:'2 plans after',dark:'3 dark',sign:'4 signature photo',face:'5 passport photo'}))raw[k]=take(`raw2/${n}.png`,k+'.png');
const menu={};for(const k of ['more','fit','pdf','form','proof','report','copy','main','page','long'])menu[k]=take(`menu/${k}.png`,`menu-${k}.png`);
const files={
whole:take('view/whole.png','whole-page.png'),first:take('view/first.png','first-screen.png'),
small:take(A+'5 id card under 50 KB.jpg','id-card-under-50-kb.jpg'),pdf:take(A+'1 table on A4.pdf','all-on-a4.pdf'),pdf1:take('view/pdf-1.png','pdf-page.png'),
mark:take(A+'5 id card marked.png','id-card-marked.png'),date:take(A+'1 table with date.png','table-with-date.png'),
docx:take(A+'1 table steps.docx','steps.docx'),word:take('view/word-1.png','word-page.png'),xlsx:take(A+'1 table pictures.xlsx','pictures.xlsx'),excel:take('view/excel-1.png','excel-page.png'),
cover:take(A+'4 chat covered.png','chat-covered.png'),p1:take(A+'8 long part.png','long-part-1.png'),p2:take(A+'8 long part (2).png','long-part-2.png'),exact:take(A+'7 after 1280x720.png','exact-1280x720.png'),
pair:take('view/pair.png','before-and-after.png'),
seal:take(B+'1 plans before with checked date.png','with-checked-date.png'),sealcheck:take('view/check.png','check-page.png'),
changed:take(B+'1 plans before what changed.png','what-changed.png'),light:take(B+'3 dark light.png','dark-made-light.png'),
border:take(B+'1 plans before border.png','with-border.png'),signed:take(B+'4 signature photo signature.png','signature-cut-out.png'),
photos:take(B+'5 passport photo photos on A4.pdf','photos-on-a4.pdf'),photos1:take('view/photos.png','photos-page.png'),
...Object.fromEntries(['word-before','word-found','slide-0','slide-1','slide-2','click-0','click-1','click-2','wide','wide-first'].map(n=>[n,take(`v9/${n}.png`,n+'.png')])),
};
const G={form:'For a form or an office',proof:'For proof',report:'For a report or a guide',copy:'Copy the words or numbers'};
// slug, title, who, problem, where in the menu, what to press, extra step, before, after, files, good to know
const U=[
{s:'whole-web-page',t:'Get a whole web page in one picture',who:'Anyone who needs a price list, a notice or a long article as proof or to read later.',
 why:'A normal screenshot only takes what fits on the screen. For the rest, people take ten screenshots and join them by hand.',
 steps:[['Open the page and press <b>Win + Shift + S</b>.'],['Click <b>Whole web page</b> in the row of tools. It is there when a browser is in front.','page','The row of tools, with Whole web page'],['Take your hand off the mouse. Blink goes to the top of the page, scrolls down by itself, and shows the picture when it reaches the end. Press Esc to stop early and keep what it has.']],
 a:['What fits on the screen',pic(files.first,'The first screen of a long page')],b:['What Blink gives you (scroll inside it)',pic(files.whole,'One very tall picture with all 60 parts of the page',1)],f:[[files.whole,'The whole page as one picture']],
 know:'A video or an advert that keeps moving can stop it early. You keep the part it captured.'},
{s:'picture-of-every-slide',t:'Get a picture of every slide',g:'take',isnew:1,wide:1,who:'Students, and anyone in an online class, a webinar or a meeting.',
 why:'You take a screenshot at every new slide, miss two of them, and hear nothing of what was said. Or you ask for the slides, and nobody sends them.',
 steps:[['Press <b>Win + Shift + S</b> and press <b>Record</b>.'],['Click the window with the slides, or drag a box round them.'],['Press <b>Every slide</b>. Blink counts 3, 2, 1. After that it takes one picture each time a new slide stops moving.'],['When the class is over, press <b>Stop</b>. All the slides are together in the corner. Drag them into a chat, or press <b>More</b> and make one PDF or a Word file.']],
 a:['The first slide',pic(files['slide-0'],'Slide 1 in a white window')],b:['The next two. Blink kept each slide once',`<div class="pair">${pic(files['slide-1'],'Slide 2')}${pic(files['slide-2'],'Slide 3')}</div>`],f:[[files['slide-0'],'Slide 1'],[files['slide-1'],'Slide 2'],[files['slide-2'],'Slide 3']],
 know:'Drag the box round the slide only. A teacher’s camera or a video inside the box keeps moving, and Blink waits for the picture to stand still. It stops at 300 pictures. Ask before you copy slides that are not yours.'},
{s:'picture-at-every-click',t:'Get a picture at every click',g:'report',isnew:1,wide:1,who:'Support staff, trainers, testers, and anyone who has to show others how a program works.',
 why:'To write a guide, people do one step, stop, take a screenshot, draw a circle on it, and go back to the program. For twenty steps, they do that twenty times.',
 steps:[['Press <b>Win + Shift + S</b> and press <b>Record</b>.'],['Click the window you want to show, or drag a box round it.'],['Press <b>Every click</b>. Then do the work as you always do. Blink takes a picture at each click and puts a red ring where you clicked.'],['Press <b>Stop</b>. Then press <b>More</b>, point at <b>For a report or a guide</b>, and choose <b>Word file with numbered steps</b>.','report','The menu, open at For a report or a guide']],
 a:['The first click',pic(files['click-0'],'A sheet with a red ring round the clicked cell, 614')],b:['The next two clicks',`<div class="pair">${pic(files['click-1'],'The same sheet, the ring is round 928')}${pic(files['click-2'],'The same sheet, the ring is round 435')}</div>`],f:[[files['click-0'],'Click 1'],[files['click-1'],'Click 2'],[files['click-2'],'Click 3']],
 know:'Only clicks inside your box are taken. What you type is not recorded, but it is in the picture if it is on the screen. Cover passwords and names before you share the guide.'},
{s:'wide-sheet-in-one-picture',t:'Get a wide sheet in one picture',g:'take',isnew:1,wide:1,who:'Accountants, planners, and anyone whose table goes on to the right.',
 why:'The sheet has 24 columns and the screen shows 7. People take three or four screenshots and join them by hand.',
 steps:[['Press <b>Win + Shift + S</b> and press <b>Long page</b>.'],['Hold <b>Shift</b> and click the sheet, or hold <b>Shift</b> and drag a box round the cells.','long','The capture screen with Long page chosen, and the line: Hold Shift to go sideways, for a wide sheet'],['Take your hand off the mouse. Blink scrolls to the right by itself and joins the parts. Press Esc to stop early and keep what it has.']],
 a:['What fits on the screen: 7 columns',pic(files['wide-first'],'A sheet from Month 1 to Month 7')],b:['What Blink gives you: all 24 columns',pic(files.wide,'The same sheet from Month 1 to Month 24 in one wide picture')],f:[[files.wide,'The whole sheet as one picture']],
 know:'You can also right-click Blink near the clock and choose <b>Wide sheet, sideways</b>. We tried it on a table in a Windows program, not in Excel itself. If your Excel does not scroll, please tell us.'},
{s:'find-a-word-on-the-screen',t:'Find a word on a screen that has no search',g:'copy',isnew:1,who:'Anyone with a long list, a scanned page or an old program where Ctrl + F does nothing.',
 why:'The name is somewhere on the screen, and the program has no search. So you read every row with your finger.',
 steps:[['Press <b>Win + Shift + S</b>, then <b>Ctrl + F</b>.'],['Type the word, name or number, and press <b>Find it</b>.'],['Blink puts a yellow frame round every place it finds. Click anywhere to clear the frames.']],
 a:['The screen',pic(files['word-before'],'A table with many numbers and month names')],b:['Looking for “month 23”',pic(files['word-found'],'The same table with a yellow frame round Month 23')],f:[[files['word-found'],'The picture with the frame']],
 know:'It looks at what is on the screen now, not at the part you have to scroll to. It reads the words on your PC, and it can miss small or blurred ones. Windows must have text reading for your language.'},
{s:'photo-under-50-kb',t:'Make a photo or screenshot fit under 50 KB',who:'Anyone filling a government, exam or job form, and the shops that fill them for others.',m:'fit',item:'Under 50 KB',
 why:'The form says “photo must be under 50 KB” and refuses your file. People then upload their ID card to a random “photo compressor” website.',
 a:['The screenshot',pic(raw.id,'A sample ID card')],b:[`Under 50 KB (${size(files.small)})`,pic(files.small,'The same ID card, still easy to read')],f:[[raw.id,'The raw screenshot'],[files.small,'The smaller file']],
 know:'You can choose 20 KB up to 2 MB. It happens on your PC, so your ID is not sent anywhere. For a photo that is already on your PC, open it and take a screenshot of it.'},
{s:'screenshots-in-one-pdf',t:'Put many screenshots in one PDF',who:'Offices, claims, tax complaints, college and HR files.',m:'pdf',item:'Best quality, or a size limit',
 why:'The office wants one PDF. When people print screenshots one by one, big ones are cut over several pages.',pre:'Take the screenshots one after another. They pile up in the corner.',
 a:['One of 8 screenshots',pic(raw.table,'A purchase register')],b:['Page 1 of the PDF',pic(files.pdf1,'The register on an A4 page')],f:[[raw.table,'One raw screenshot'],[files.pdf,'The PDF with all 8']],
 know:'The pages are in the order you took them. A long screenshot goes on to the next page. If the website has a limit, choose a size like 500 KB.'},
{s:'date-others-can-check',t:'Add a date that others can check',who:'Auditors, tenants, sellers, journalists, and anyone who will be asked “how do I know you did not just type that date?”',g:'proof',item:'Add a date that others can check',isnew:1,
 why:'Anyone can type a date on a picture, so a typed date proves little.',
 more:['The first time, Blink tells you what it sends. Press <b>OK</b>. You need internet for this one.','Send the file as a <b>document</b>, not as a photo. The other person drops it on <a href="/check">blink.wedevit.in/check</a> and sees when it was signed, and whether anyone changed it.'],
 a:['The picture, with the date on it',pic(files.seal,'A screenshot with the time, the window name and the check address below it')],b:['What the other person sees on the check page',pic(files.sealcheck,'The check page says this exact picture existed at a date and time, and nobody has changed it')],f:[[files.seal,'The signed picture. Try it on the check page']],
 know:'It proves that this exact file existed at that time, by our website’s clock, and that nobody changed it after that. It does not prove when the screenshot was first taken, or that the page in it was genuine. Your picture is not sent. Only its fingerprint is: 64 letters and numbers.'},
{s:'date-time-window-name',t:'Write the date, time and window name on it',who:'Accountants, support staff, and anyone who files many screenshots.',g:'proof',item:'Write the date, time and window on it',
 why:'Months later nobody knows when a screenshot was taken, or from which program.',
 a:['The screenshot',pic(raw.table,'A purchase register without a date')],b:['With the date and the window’s name',pic(files.date,'The same register with the date, the time and the window name below')],f:[[raw.table,'The raw screenshot'],[files.date,'The dated picture']],
 know:'This is the time on your own PC, and it works without internet. If someone must be able to check it, use <a href="/uses/date-others-can-check">a date that others can check</a>.'},
{s:'only-for-this-bank',t:'Write “Only for my bank loan” across an ID',who:'Anyone who sends a copy of an Aadhaar card, a PAN card or a passport.',g:'proof',item:'Write “Only for …” across it',
 why:'You send a copy of your ID for one thing, and it can be used for something else.',more:['Type who it is for and the date, for example “Only for my bank loan, 28 Dec 2026”, and press <b>Write it</b>.'],
 a:['The ID',pic(raw.id,'A sample ID card')],b:['The copy you send',pic(files.mark,'The ID card with the words Only for my bank loan across all of it')],f:[[raw.id,'The raw screenshot'],[files.mark,'The marked copy']],
 know:'It makes using the copy for something else harder and easier to notice. It cannot make it impossible.'},
{s:'file-fingerprint',t:'Copy a fingerprint of the file',who:'Lawyers, and people filing a police or court complaint.',g:'proof',item:'Copy the file’s fingerprint (SHA-256)',
 why:'You keep a screenshot as proof, and later you must show that nobody edited it.',
 a:['The screenshot',pic(raw.chat,'A chat kept as proof')],b:['What Blink copies',text(did('Fingerprint','4 chat').copied.split('\n').map(esc).join('<br>'))],f:[[raw.chat,'The raw screenshot']],
 know:'If one dot of the file changes, the fingerprint changes. Write it down on the day you take the screenshot. Ask a lawyer what your case needs.'},
{s:'exact-size',t:'Make a picture of an exact size',who:'People who publish apps, shop listings, courses and forms with fixed picture sizes.',g:'form',item:'Set the exact size',
 why:'The website wants 1280 x 720 and nothing else, and dragging a box to exactly that size takes many tries.',more:['Type the size, for example <b>1280 x 720</b>, and press <b>Make it</b>.'],
 a:['The screenshot',pic(raw.after,'A small screenshot')],b:['Exactly 1280 x 720',pic(files.exact,'The same screenshot in the middle of a 1280 x 720 picture')],f:[[raw.after,'The raw screenshot'],[files.exact,'The 1280 x 720 picture']],
 know:'Nothing is stretched or cut off. The empty part is white.'},
{s:'clean-signature',t:'Turn a photo of your signature into a clean one',who:'Anyone who has to upload a signature: exams, bank accounts, passports, job forms.',g:'form',item:'Clean up a signature',isnew:1,
 why:'You sign on paper and take a photo. The paper comes out grey, there is a shadow, and the form wants a signature on white.',pre:'Open the photo of your signature on the PC, press <b>Win + Shift + S</b>, and drag a box round the signature.',
 a:['The photo',pic(raw.sign,'A photo of a blue signature on grey paper, with a shadow')],b:['What Blink gives you',pic(files.signed,'The same blue signature, cut out on white')],f:[[raw.sign,'The raw photo'],[files.signed,'The clean signature']],
 know:'Use plain paper without lines, because lines stay in the picture. Then use “Make it fit a file limit” if the form says 20 KB.'},
{s:'passport-photos-on-a4',t:'Print passport photos on one A4 page',who:'Families, students, and cyber cafes that print photos every day.',g:'form',item:'Fill an A4 page with 35 x 45 mm photos',isnew:1,
 why:'You have one photo and need several printed at the right size. In Word, people copy and measure each one.',pre:'Open the photo on the PC, press <b>Win + Shift + S</b>, and drag a box round the head and shoulders.',
 a:['One photo',pic(raw.face,'A drawing of a person, in place of a photo')],b:['30 photos on one A4 page',pic(files.photos1,'An A4 page with 30 small photos and thin lines to cut along')],f:[[raw.face,'The raw photo'],[files.photos,'The page to print']],
 know:'Print it at 100 %, not “Fit to page”, or the size will be wrong. There is also a 2 x 2 inch size. Check your office’s own rules for the background and the size of the face.'},
{s:'word-guide-with-steps',t:'Make a step-by-step guide in Word',who:'Support staff, trainers, testers and office teams.',g:'report',item:'Word file with numbered steps',
 why:'For a guide, people paste every picture into Word, type a number, write a line, and do it all again.',pre:'Take a screenshot at every step, in order. They pile up in the corner.',
 a:['One of 8 screenshots',pic(raw.table,'One screenshot of the guide')],b:['Page 1 in Word',pic(files.word,'A Word page with number 1, a line to write in, and the screenshot')],f:[[raw.table,'One raw screenshot'],[files.docx,'The Word file']],
 know:'Click next to each number and write what to do.'},
{s:'test-proof-in-excel',t:'Put test screenshots down an Excel sheet',who:'Software testers and IT service companies.',g:'report',item:'Excel file with the pictures',
 why:'Testers paste screenshots into Excel and move each one into place, sometimes hundreds of times.',pre:'Take the screenshots while you test. They pile up in the corner.',
 a:['One of 8 screenshots',pic(raw.after,'A screen that was tested')],b:['The sheet in Excel',pic(files.excel,'An Excel sheet with the screenshots under each other')],f:[[raw.after,'One raw screenshot'],[files.xlsx,'The Excel file']],
 know:'Each picture has its number, its time and the name of its window above it.'},
{s:'mark-what-changed',t:'Mark what changed between two screenshots',wide:1,who:'Testers, designers, accountants, and anyone who compares two versions of a page or a price list.',g:'report',item:'Mark what changed between two',isnew:1,
 why:'Two pictures look the same and you look from one to the other to find what is different.',pre:'Take the same part of the screen twice: before, and after.',
 a:['Two screenshots. Can you see what changed?',`<div class="pair">${pic(raw.plans,'A table of hosting plans')}${pic(raw.plans2,'Almost the same table of hosting plans')}</div>`],b:['Blink marks it in red',pic(files.changed,'Both tables next to each other with a red box round every change')],f:[[raw.plans,'The first screenshot'],[raw.plans2,'The second screenshot'],[files.changed,'The marked picture']],
 know:'The two boxes do not have to be at exactly the same place. Pages that moved or scrolled a lot cannot be compared.'},
{s:'before-and-after',t:'Put before and after side by side',who:'Developers, designers, repair shops, and anyone who shows their work.',g:'report',item:'Put side by side',
 why:'You want to show what you fixed in one picture, not two.',pre:'Take the two screenshots, one after the other.',
 a:['The first screenshot',pic(raw.before,'A page where the button runs out of its box')],b:['Both in one picture',pic(files.pair,'The broken page and the fixed page next to each other')],f:[[raw.before,'The first raw screenshot'],[raw.after,'The second raw screenshot'],[files.pair,'The joined picture']],
 know:'“Put one below another” does the same from top to bottom.'},
{s:'dark-screenshot-for-printing',t:'Make a dark screenshot light for printing',who:'Developers, students, and anyone who works in dark mode and has to print or write a report.',g:'report',item:'Make a dark picture light, for printing',isnew:1,
 why:'A dark mode screenshot prints as a black block. It uses a lot of ink and is hard to read on paper.',
 a:['The dark screenshot',pic(raw.dark,'Code on a dark background')],b:['Light, ready to print',pic(files.light,'The same code on a white background, with its colours')],f:[[raw.dark,'The raw screenshot'],[files.light,'The light picture']],
 know:'Colours stay the same colour. Only light and dark change places, so a photo inside the screenshot will look wrong.'},
{s:'border-round-a-white-screenshot',t:'Add a thin border to a white screenshot',who:'Anyone who writes in Word, in an email or in a blog.',g:'report',item:'Add a thin border',isnew:1,
 why:'A white screenshot on a white page has no edge, so nobody sees where it begins.',
 a:['The screenshot',`<div class="bare">${pic(raw.plans,'A white screenshot with no edge')}</div>`],b:['With a thin border',`<div class="bare">${pic(files.border,'The same screenshot with a thin grey line round it')}</div>`],f:[[raw.plans,'The raw screenshot'],[files.border,'With the border']],
 know:'If you take several screenshots first, all of them get the border.'},
{s:'table-to-excel',t:'Copy a table from a picture into Excel',who:'Accountants, and bank and purchase staff.',g:'copy',item:'Copy as a table for Excel',
 why:'Somebody sends a photo of a table and you type it all again.',more:['Click a cell in Excel and press <b>Ctrl + V</b>.'],
 a:['The picture',pic(raw.table,'A table in a picture')],b:['What you paste in Excel',cells],f:[[raw.table,'The raw screenshot']],
 know:'Take only the rows and columns. When Blink is not sure of a number it puts a ? on it. Check the others too, because reading from a picture can go wrong.'},
{s:'table-to-markdown',t:'Copy a table as Markdown',who:'Developers who write READMEs, issues and documentation.',g:'copy',item:'Copy as a table for Markdown',isnew:1,
 why:'Writing the lines and dashes of a Markdown table by hand is slow.',
 a:['The picture',pic(raw.table,'A table in a picture')],b:['What you paste',`<div class="copied"><pre>${esc(did('Markdown','1 table').copied)}</pre></div>`],f:[[raw.table,'The raw screenshot']],
 know:'Works in GitHub, Notion, Obsidian and other places that read Markdown tables. Check the numbers.'},
{s:'add-up-numbers',t:'Add up the numbers in a picture',who:'Shops, cash counters and accounts staff.',g:'copy',item:'Copy the total of the numbers',
 why:'You have a picture of a list of amounts and type every one into a calculator.',
 a:['The picture',pic(raw.table,'A purchase register')],b:['What Blink says (the total is copied)',text(esc(did('Total','1 table').said))],f:[[raw.table,'The raw screenshot']],
 know:'Blink shows the sum it did, so you can check it. If a number is not clear, it is left out and Blink says so.'},
{s:'copy-words-clean',t:'Copy words without broken lines',who:'Writers, translators and developers.',g:'copy',item:'Copy the words without line breaks',
 why:'You copy words out of a picture and every line breaks in the middle of a sentence.',
 a:['The picture',pic(raw.chat,'Two messages with lines that wrap')],b:['What you paste',did('Text','4 chat').copied.split('\n\n').map(t=>text(esc(t))).join('')],f:[[raw.chat,'The raw screenshot']],
 know:'Paragraphs and lists stay as they are.'},
{s:'payment-number',t:'Copy the payment number from a payment screenshot',who:'Shops that sell on WhatsApp and Instagram.',g:'copy',item:'Copy the payment number (UTR)',
 why:'A customer sends a payment screenshot, and you read 12 digits off it and type them into the bank app.',
 a:['The screenshot',pic(raw.payment,'A sample payment screen')],b:['What Blink copies',text(did('Payment','3 payment').copied)],f:[[raw.payment,'The raw screenshot']],
 know:'Blink cannot tell you if a payment is real, because a screenshot can be made up. Look for the number in your own bank account.'},
{s:'black-out-a-name',t:'Black out one name everywhere',who:'Teachers, HR, hospitals and support staff.',m:'main',item:'Black out a word everywhere',
 why:'You cover a name by hand everywhere it shows, and it is easy to miss one.',more:['Type the name and press <b>Cover it</b>.'],
 a:['The chat',pic(raw.chat,'A chat where the name Sharma shows twice')],b:['“Sharma” covered everywhere',pic(files.cover,'The same chat with every Sharma covered in black')],f:[[raw.chat,'The raw screenshot'],[files.cover,'The covered picture']],
 know:'Look over the picture before you send it. Blink can miss a name that is very small or hard to read.'},
{s:'long-picture-for-whatsapp',t:'Send a long picture that people can read on WhatsApp',who:'Teachers, shops, sales people and families.',m:'main',item:'Cut a long page for WhatsApp',
 why:'WhatsApp makes a tall picture smaller, until nobody can read the words.',
 a:['One tall picture',pic(raw.long,'A tall price list',1)],b:['The first piece',pic(files.p1,'The first piece of the price list')],f:[[raw.long,'The raw picture'],[files.p1,'Piece 1'],[files.p2,'Piece 2']],
 know:'The cuts are between the lines, never through the words. Send the pieces together and they arrive in order.'},
];
for(const u of U)if(!u.steps){
  u.steps=[[u.pre||'Press <b>Win + Shift + S</b> and drag a box round what you need.'],['Press <b>More</b> on the small picture in the corner.','more','The small picture in the corner. More is the last button'],
    [u.m==='fit'?`Point at <b>Make it fit a file limit</b> and choose <b>${u.item}</b>.`:u.m==='pdf'?`Point at <b>One PDF on A4 pages</b> and choose <b>${u.item}</b>.`:u.m==='main'?`Choose <b>${u.item}</b>.`:`Point at <b>${G[u.g]}</b> and choose <b>${u.item}</b>.`,u.m||u.g,'The menu, open at that place'],
    ...(u.more?u.more.map(t=>[t]):[]),...(u.g==='copy'||u.s==='date-others-can-check'?[]:['The new file is in the corner. <b>Paste</b> it, or <b>drag</b> it into your form, chat or email.'].map(t=>[t]))];
  if(u.g==='copy'&&!u.more)u.steps.push(['Press <b>Ctrl + V</b> where you want it.']);
}
const guide=(u,n)=>`<p class="lead">${u.why}</p>
  <p><b>Who it is for:</b> ${u.who}</p>
  <div class="two${u.wide?' wide':''}"><figure><figcaption>${u.a[0]}</figcaption>${u.a[1]}</figure><figure><figcaption>${u.b[0]}</figcaption>${u.b[1]}</figure></div>
  <h${n}>How to do it</h${n}>
  <ol class="steps">${u.steps.map(([t,k,alt])=>`<li>${t}${k?`<div class="shot"><img src="/uses/${menu[k]}" width="${dims(menu[k])[0]}" height="${dims(menu[k])[1]}" alt="${alt}" loading="lazy"></div>`:''}</li>`).join('')}</ol>
  <h${n}>Good to know</h${n}>
  <p>${u.know}</p>`;
const got=u=>`<h2>The real files</h2>
  <p>All names, numbers and amounts in them are made up.</p>
  ${u.f.map(([f,t])=>`<p class="raw"><a href="/uses/${f}" download>${t}</a> (${size(f)})</p>`).join('')}`;
const foot='<footer><p class="small">Blink is built on <a href="https://github.com/Microck/enquadre">enquadre</a> by Microck, and is free software (AGPL-3.0). <a href="/privacy">Privacy</a></p></footer>';
const page=(url,title,about,h1,intro,back,main,extra='')=>`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${title} | Blink</title>
<meta name="description" content="${about}">
<link rel="canonical" href="${SITE}${url}">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${about}">
<meta property="og:image" content="${SITE}/card.png">
<meta name="theme-color" content="#fbb518">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/uses.css">${extra}
</head>
<body>
<header class="uses-top">
  <p>${back}</p>
  <h1>${h1}</h1>
  ${intro}
</header>
<main class="uses">
${main}
</main>
${foot}
</body>
</html>
`;
const plain=t=>t.replace(/<[^>]+>/g,'').replace(/"/g,'&quot;');
const get='<p class="get"><a class="btn down" href="/Blink-Setup.exe" download>Download Blink for Windows<small>Free</small></a></p>';
U.forEach((u,i)=>{const next=U[(i+1)%U.length];
fs.writeFileSync(`${out}/${u.s}.html`,page('/uses/'+u.s,u.t,plain(u.why),u.t,'','<a href="/uses">← All uses</a>',`<article>
  ${guide(u,2)}
  ${got(u)}
  ${get}
  <p class="raw">Next: <a href="/uses/${next.s}">${next.t}</a></p>
</article>`))});
const part=(name,list)=>`<section>
  <h2>${name}</h2>
  <ul class="list">${list.map(u=>`<li><a href="/uses/${u.s}"><b>${u.t}</b>${u.isnew?' <span class="fresh">New</span>':''}<span>${u.why}</span></a></li>`).join('')}</ul>
</section>`;
fs.writeFileSync(pub+'/uses.html',page('/uses','What you can do with a screenshot in Blink',`${U.length} everyday screenshot problems, each with a short guide, real pictures and the files to try.`,'What you can do with a screenshot',
`<p>Here are ${U.length} problems people have, and how Blink solves each one. Every guide shows the steps with real pictures, and has the raw files so you can try it. The pictures stay on your PC.</p>
  <p><a class="btn" href="/uses/blink-guide.pdf" download>Download all of them as one PDF</a></p>`,'<a href="/">← Blink</a>',
[part('Take it',U.filter(u=>u.s==='whole-web-page'||u.g==='take')),part(G.form,U.filter(u=>u.g==='form'||u.m==='fit'||u.m==='pdf')),part(G.proof,U.filter(u=>u.g==='proof')),part(G.report,U.filter(u=>u.g==='report')),part('Find, copy or add up words and numbers',U.filter(u=>u.g==='copy')),part('Before you send it',U.filter(u=>u.m==='main'))].join('\n')+`
<section><h2>Where these came from</h2><p>We searched for where people run into these problems, and wrote down every link. <a href="https://github.com/basithladdu/blink/blob/blink/docs/USES.md">Read the list and its sources</a>.</p>${get}</section>`));
// The same guides, one after another, for the PDF. Printed by Edge, not published.
fs.writeFileSync(import.meta.dirname+'/guide.html',page('/uses','Blink guide','','What you can do with a screenshot in Blink',`<p>${U.length} short guides. All names, numbers and amounts are made up. The files are at blink.wedevit.in/uses.</p><p>Blink is built on enquadre, an open source app by Microck: github.com/Microck/enquadre</p>`,'blink.wedevit.in',U.map((u,i)=>`<section class="guide-page"><h2>${i+1}. ${u.t}</h2>${guide(u,3)}</section>`).join('\n')).replace(/loading="lazy"/g,'').replace(' (scroll inside it)','').replace(foot,''));
const map=fs.readFileSync(pub+'/sitemap.xml','utf8').replace(/<url><loc>[^<]*\/(uses|check)[^<]*<\/loc>.*?<\/url>/g,'');
fs.writeFileSync(pub+'/sitemap.xml',map.replace('</urlset>',['/uses','/check',...U.map(u=>'/uses/'+u.s)].map(u=>`<url><loc>${SITE}${u}</loc><lastmod>2026-12-29</lastmod></url>`).join('')+'</urlset>'));
fs.writeFileSync(pub+'/uses.css',`.uses-top{background:#fbb518;padding:28px 22px 48px}
.uses-top>*{max-width:980px;margin-inline:auto}
.uses-top h1{font-size:clamp(2.2rem,6vw,4rem);letter-spacing:-.03em;margin-block:20px 14px;text-wrap:balance}
.uses-top p+p{margin-top:14px}
.uses{max-width:1024px;margin:0 auto;padding:20px 22px 24px}
.uses section{padding-top:44px}
.uses article{padding-top:16px}
.uses h2{font-size:clamp(1.5rem,3.6vw,2.1rem);letter-spacing:-.02em;margin:36px 0 12px}
.uses section>h2:first-child{margin-top:0}
.uses section>p,.uses article>p{max-width:44em;margin-bottom:10px}
.uses section>ul:not(.list){margin:0 0 10px;padding-left:1.3em;max-width:44em}
.uses section>ul:not(.list) li{padding:5px 0;list-style:disc}
.lead{font-size:1.2em}
.two{display:grid;grid-template-columns:1fr 1fr;gap:20px;margin:18px 0 12px;align-items:start}
.two figure{margin:0;min-width:0}
.two figcaption{font-weight:700;margin-bottom:8px}
.pic{border:2px solid #1c1830;border-radius:10px;overflow:hidden;background:#fff}
.pic+.pic{margin-top:12px}
.pic img{display:block;width:100%;height:auto}
.pic.tall{height:460px;overflow-y:auto}
.bare .pic{border:0;border-radius:0}
.cells{overflow-x:auto}
.cells table{border-collapse:collapse;font-size:1rem;width:100%}
.cells td{border:1px solid #b9b5c8;padding:6px 10px;text-align:left}
.copied{border:2px dashed #1c1830;border-radius:10px;padding:16px;margin-bottom:12px;overflow-wrap:anywhere}
.copied pre{margin:0;font-size:.85rem;overflow-x:auto}
.raw{font-size:1rem}
.steps{margin:0;padding-left:1.4em;max-width:44em}
.steps li{padding:8px 0;border:0}
.shot{margin-top:10px}
.shot img{display:block;max-width:100%;height:auto;border-radius:10px}
.list{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:1fr 1fr;gap:14px}
.list li{border:0;padding:0}
.list a{display:block;height:100%;padding:16px 18px;border:2px solid #1c1830;border-radius:12px;color:inherit;text-decoration:none}
.list a:hover{background:#fff4d9}
.list a>span:last-child{display:block;margin-top:6px;font-size:1rem;line-height:1.45}
.fresh{display:inline-block;padding:0 8px;border-radius:6px;background:#fbb518;font-size:.9rem;font-weight:700}
.drop{border:3px dashed #1c1830;border-radius:16px;padding:44px 20px;text-align:center;background:#fff4d9;margin-top:24px}
.drop.over{background:#fbb518}
.drop p+p{margin-top:16px}
.off{position:absolute;opacity:0;width:1px;height:1px}
.drop:has(.off:focus-visible) .btn{outline:3px solid #1c1830;outline-offset:3px}
#say{text-align:left}
#say:focus{outline:0}
#say.yes,#say.no{margin-top:24px;padding:24px;border:3px solid #187a35;border-radius:16px}
#say.no{border-color:#c62828}
#say h2{margin:0}
#say p{margin:10px 0 0;max-width:44em}
.uses+footer{max-width:1024px;margin-inline:auto;padding-inline:22px}
.uses+footer p{margin-inline:0}
.two.wide{grid-template-columns:1fr}
.pair{display:grid;grid-template-columns:1fr 1fr;gap:12px}
.pair .pic+.pic{margin-top:0}
#say img{display:block;max-width:100%;max-height:420px;margin-top:18px;border:2px solid #1c1830;border-radius:8px}
.uses h3{font-size:1.2rem;margin:18px 0 6px}
@media (max-width:700px){.two,.list{grid-template-columns:1fr}}
@page{size:A4;margin:12mm}
@media print{body{print-color-adjust:exact;-webkit-print-color-adjust:exact}.uses-top{padding:20px}.uses{padding:0;font-size:13px}.guide-page{break-before:page;padding-top:0!important}.guide-page .two{margin:10px 0 8px}.pic img{max-height:225px;width:auto;max-width:100%;margin:0 auto}.wide .pic img{max-height:135px}.wide .pair .pic img{max-height:120px}.pic.tall{height:225px;overflow:hidden}.pic.tall img{max-height:none;width:100%}.steps li{padding:3px 0;break-inside:avoid}.shot{margin-top:5px}.shot img{max-height:175px;width:auto;margin:0}.steps li:nth-child(2) .shot img{max-height:100px}.uses .copied pre{font-size:9px}}
`);
console.log(U.length,'uses');
