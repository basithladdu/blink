// Builds public/uses.html and copies its raw documents. Run: node landing/uses/make.mjs <folder with raw, made, view>
// Every name, number and amount in the documents is invented. The files are what Blink really made.
import fs from 'fs';import path from 'path';
const from=process.argv[2],pub=path.join(import.meta.dirname,'../public'),out=pub+'/uses';
fs.rmSync(out,{recursive:true,force:true});fs.mkdirSync(out,{recursive:true});
const D='made/Blink_2026-12-28_14-05-0';
const size=f=>{const n=fs.statSync(out+'/'+f).size;return n<1e6?Math.ceil(n/1000)+' KB':(n/1e6).toFixed(1)+' MB'};
const take=(src,name)=>{fs.copyFileSync(path.join(from,src),out+'/'+name);return name};
const dims=f=>{const b=fs.readFileSync(out+'/'+f);if(b[0]===137)return [b.readUInt32BE(16),b.readUInt32BE(20)];for(let i=2;i<b.length;){const m=b[i+1],l=b.readUInt16BE(i+2);if(m>=0xc0&&m<=0xc3)return [b.readUInt16BE(i+7),b.readUInt16BE(i+5)];i+=2+l}};
const img=(f,alt,tall)=>{const [w,h]=dims(f);return `<div class="pic${tall?' tall':''}"${tall?' tabindex="0" role="group" aria-label="Scroll to see the whole picture"':''}><img src="/uses/${f}" width="${w}" height="${h}" alt="${alt}" loading="lazy"></div>`};
const link=(f,t)=>`<p class="raw"><a href="/uses/${f}" download>${t}</a> (${size(f)})</p>`;
const raw={};for(const [k,n] of Object.entries({table:'1 table',amounts:'2 amounts',payment:'3 payment',chat:'4 chat',id:'5 id card',before:'6 before',after:'7 after',long:'8 long'}))raw[k]=take(`raw/${n}.png`,k+'.png');
const M=(src,name)=>take(D+src,name);
// What Blink copied, straight from its own log.
const log=fs.readFileSync(path.join(from,'try.log'),'utf8').replace(/\r/g,'');
const did=(task,file)=>{const b=log.split('\n== ').find(b=>b.startsWith(task+' ["Blink_2026-12-28_14-05-0'+file+'"]')).split('\n');return {said:b[1],copied:b.slice(3).join('\n').replace(/\n+$/,'')}};
const rows=did('Table','1 table').copied.split('\n').map(r=>r.split('\t'));
const sheet=`<div class="cells"><table>${rows.map((r,i)=>`<tr>${r.map(c=>`<td>${c}</td>`).join('')}</tr>`).join('')}</table></div>`;
const text=t=>`<div class="copied"><p>${t}</p></div>`;
const f={
whole:take('view/whole.png','whole-page.png'),first:take('view/first.png','first-screen.png'),
small:M('5 id card under 50 KB.jpg','id-card-under-50-kb.jpg'),pdf:M('1 table on A4.pdf','all-on-a4.pdf'),pdf1:take('view/pdf-1.png','pdf-page.png'),
mark:M('5 id card marked.png','id-card-marked.png'),date:M('1 table with date.png','table-with-date.png'),
docx:M('1 table steps.docx','steps.docx'),word:take('view/word-1.png','word-page.png'),xlsx:M('1 table pictures.xlsx','pictures.xlsx'),excel:take('view/excel-1.png','excel-page.png'),
cover:M('4 chat covered.png','chat-covered.png'),p1:M('8 long part.png','long-part-1.png'),p2:M('8 long part (2).png','long-part-2.png'),exact:M('7 after 1280x720.png','exact-1280x720.png'),
};
// Before and after joined by Blink from two pictures.
f.pair=take('view/pair.png','before-and-after.png');
const uses=[
['The whole web page in one picture','You need a full web page: a price list, a notice, a long article. A normal screenshot only takes what fits on the screen, and scrolling and joining ten pictures takes ages.','Press Win + Shift + S on the page and click <b>Whole web page</b>. Blink goes to the top, scrolls down by itself like a person would, and gives you one sharp picture. You do not touch the mouse.',img(f.first,'The first screen of a long page: only parts 1 and 2 show'),img(f.whole,'One very tall picture with all 60 parts of the same page',1),link(f.whole,'The whole page, 1454 x 18070 dots'),'What fits on the screen','What Blink gives (scroll inside it)'],
['A picture small enough for a form','The form says “photo must be under 50 KB” and refuses your file. People put their ID on random “compressor” websites to fix it.','More, <b>Make it fit a file limit</b>, Under 50 KB. It happens on your PC. The ID is not sent anywhere.',img(raw.id,'A sample ID card'),img(f.small,'The same ID card, still readable'),link(f.small,'The smaller file'),`The screenshot`,`Under 50 KB (${size(f.small)})`],
['Many screenshots in one PDF','An office asks for one PDF. Printing screenshots one by one cuts big ones over many pages.','Take several screenshots, then More, <b>One PDF on A4 pages</b>. A long one goes on to the next page.',img(raw.table,'A purchase register'),img(f.pdf1,'The register on an A4 page'),link(f.pdf,'The PDF, 8 screenshots on 12 pages'),'One of 8 screenshots','Page 1 of the PDF'],
['The date and window written on the picture','An auditor says a screenshot without a date proves nothing.','More, <b>Write the date, time and window on it</b>.',img(raw.table,'A purchase register without a date'),img(f.date,'The same register with the date, time and window name below'),link(f.date,'The dated picture'),'The screenshot','With the date and the window’s name'],
['“Only for my bank loan” across an ID','You send a copy of your ID for one thing, and it can be used for something else.','More, <b>Write “Only for …” across it</b>, and type who it is for.',img(raw.id,'A sample ID card'),img(f.mark,'The ID card with the words Only for my bank loan across all of it'),link(f.mark,'The marked copy'),'The ID','The copy you send'],
['Steps for a guide, in Word','You write a guide and paste every picture by hand, then number it.','Take the screenshots in order, then More, <b>Word file with numbered steps</b>. Click under each number and write.',img(raw.table,'One screenshot of the guide'),img(f.word,'A Word page with number 1, a line to write in, and the screenshot'),link(f.docx,'The Word file'),'One of 8 screenshots','Page 1 in Word'],
['A table in a picture, back in Excel','Somebody sends a photo of a table and you type it all again.','More, <b>Copy as a table for Excel</b>, then paste. If Blink is not sure of a number it puts a ? on it, so check those.',img(raw.table,'A table in a picture'),sheet,'','The picture','What you paste in Excel'],
['Add up the numbers in a picture','You type every amount into a calculator.','More, <b>Copy the total of the numbers</b>. Blink shows the sum it did, so you can check it.',img(raw.table,'A purchase register'),text(did('Total','1 table').said),'','The picture','What Blink says (the total is copied)'],
['Test proof in an Excel sheet','Testers paste hundreds of screenshots into Excel and line them up by hand.','More, <b>Excel file with the pictures</b>. Each one is placed under the last, with its time.',img(raw.after,'A screen that was tested'),img(f.excel,'An Excel sheet with screenshots under each other'),link(f.xlsx,'The Excel file'),'One of 8 screenshots','The sheet in Excel'],
['Before and after, side by side','You want to show what you fixed, in one picture.','Take two screenshots, then More, <b>Put side by side</b>.',img(raw.before,'A page where the button runs out of its box'),img(f.pair,'The broken page and the fixed page next to each other'),link(f.pair,'The joined picture'),'The first screenshot','Both in one picture'],
['A long picture people can read on WhatsApp','WhatsApp shrinks a tall picture until nobody can read it.','More, <b>Cut a long page for WhatsApp</b>. You get pieces that stay readable, cut between the lines.',img(raw.long,'A tall price list',1),img(f.p1,'The first piece of the price list'),link(f.p1,'Piece 1')+link(f.p2,'Piece 2'),'One tall picture','The first piece'],
['Black out one name everywhere','You cover a name by hand and miss one.','More, <b>Black out a word everywhere</b>, and type the name. Look over the picture before you send it.',img(raw.chat,'A chat where the name Sharma shows twice'),img(f.cover,'The same chat with every Sharma covered in black'),link(f.cover,'The covered picture'),'The chat','“Sharma” covered everywhere'],
['A picture of an exact size','An app store wants 1280 x 720 and nothing else.','More, <b>Set the exact size</b>. Nothing is stretched or cut off.',img(raw.after,'A small screenshot'),img(f.exact,'The same screenshot in the middle of a 1280 x 720 picture'),link(f.exact,'The 1280 x 720 picture'),'The screenshot','Exactly 1280 x 720'],
['Words out of a picture, without broken lines','You copy words from a picture and every line is broken in the middle.','More, <b>Copy the words without line breaks</b>.',img(raw.chat,'Two messages with lines that wrap'),did('Text','4 chat').copied.split('\n\n').map(text).join(''),'','The picture','What you paste'],
['The payment number from a payment screenshot','A shop reads 12 digits off a customer’s screenshot and types them into the bank app.','More, <b>Copy the payment number (UTR)</b>. Blink cannot tell you if a payment is real. Check the number in your bank.',img(raw.payment,'A sample payment screen'),text(did('Payment','3 payment').copied),'','The screenshot','What Blink copies'],
['A fingerprint that shows if a file was changed','You keep a screenshot as proof and must show nobody edited it.','More, <b>Copy the file’s fingerprint</b>. If one dot changes, the fingerprint changes. Ask a lawyer what your case needs.',img(raw.chat,'A chat kept as proof'),text(did('Fingerprint','4 chat').copied.replace(/\n/g,'<br>')),'','The screenshot','What Blink copies'],
];
const page=`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>What you can do with a screenshot in Blink</title>
<meta name="description" content="${uses.length} everyday screenshot problems, each with the screenshot, what Blink made from it, and the real file to open yourself.">
<link rel="canonical" href="https://blink.wedevit.in/uses">
<meta property="og:title" content="What you can do with a screenshot in Blink">
<meta property="og:description" content="${uses.length} everyday problems, each with the screenshot and what Blink made from it.">
<meta property="og:image" content="https://blink.wedevit.in/card.png">
<meta name="theme-color" content="#ffb91d">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/uses.css">
</head>
<body>
<header class="uses-top">
  <p><a href="/">← Blink</a></p>
  <h1>What you can do with a screenshot</h1>
  <p>Here are ${uses.length} problems people have. For each one you see the screenshot, then what Blink really made from it. You can open the same files yourself. All names, numbers and amounts are made up. Nothing leaves your PC.</p>
  <p>After you take a screenshot, Blink shows a small picture in the corner. <b>More</b> is a button on it.</p>
</header>
<main class="uses">
<ol class="jump">${uses.map((u,i)=>`<li><a href="#u${i+1}">${u[0]}</a></li>`).join('')}</ol>
${uses.map((u,i)=>`<section id="u${i+1}">
  <h2>${i+1}. ${u[0]}</h2>
  <p>${u[1]}</p>
  <p>${u[2]}</p>
  <div class="two"><figure><figcaption>${u[6]}</figcaption>${u[3]}</figure><figure><figcaption>${u[7]}</figcaption>${u[4]}</figure></div>
  ${link(u[3].match(/uses\/([^"]+)/)[1],'The raw screenshot')}${u[5]}
</section>`).join('\n')}
<section><h2>Where these came from</h2><p>We searched for where people run into these problems, and wrote down every link. <a href="https://github.com/basithladdu/blink/blob/blink/docs/USES.md">Read the list and its sources</a>.</p>
<p><a class="btn" href="/Blink-Setup.exe" download>Download Blink for Windows</a></p></section>
</main>
<footer><p class="small">Blink is built on <a href="https://github.com/Microck/enquadre">enquadre</a> by Microck, and is free software (AGPL-3.0). <a href="/privacy">Privacy</a></p></footer>
</body>
</html>
`;
fs.writeFileSync(pub+'/uses.html',page);
fs.writeFileSync(pub+'/uses.css',`.uses-top{background:#ffb91d;padding:28px 22px 48px}
.uses-top>*{max-width:980px;margin-inline:auto}
.uses-top h1{font-size:clamp(2.2rem,6vw,4rem);letter-spacing:-.03em;margin-block:20px 14px}
.uses-top p+p{margin-top:10px}
.uses{max-width:1024px;margin:0 auto;padding:36px 22px 24px}
.jump{margin:0;padding:0 0 0 1.4em;columns:2;column-gap:40px}
.jump li{border:0;padding:4px 0;break-inside:avoid}
.uses section{padding-top:64px}
.uses h2{font-size:clamp(1.5rem,3.6vw,2.1rem);letter-spacing:-.02em;margin-bottom:12px}
.uses section>p{max-width:44em;margin-bottom:10px}
.two{display:grid;grid-template-columns:1fr 1fr;gap:20px;margin:18px 0 12px;align-items:start}
.two figure{margin:0;min-width:0}
.two figcaption{font-weight:700;margin-bottom:8px}
.pic{border:2px solid #1c1830;border-radius:10px;overflow:hidden;background:#fff}
.pic img{display:block;width:100%;height:auto}
.pic.tall{height:460px;overflow-y:auto}
.cells{overflow-x:auto}
.cells table{border-collapse:collapse;font-size:1rem;width:100%}
.cells td,.cells th{border:1px solid #b9b5c8;padding:6px 10px;text-align:left}
.copied{border:2px dashed #1c1830;border-radius:10px;padding:16px;margin-bottom:12px;overflow-wrap:anywhere}
.raw{font-size:1rem}
@media (max-width:700px){.two{grid-template-columns:1fr}.jump{columns:1}}
`);
console.log(uses.length,'uses',fs.readdirSync(out).length,'files');
