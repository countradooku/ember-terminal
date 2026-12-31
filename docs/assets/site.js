(() => {
  const revision = new URL(document.currentScript.src).search;
  const $ = sel => document.querySelector(sel);
  const icons = {
    right:'M4 12h16m-6-6 6 6-6 6',
    search:'M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0M16 16l6 6',
    menu:'M3 7h18M3 17h18',
    folder:'M2 5h8l2 3h10v12H2z',
    pause:'M9 5v14m6-14v14',play:'M7 4v16l12-8z',
    moon:'M21 13A9 9 0 0 1 11 3a9 9 0 1 0 10 10Z',
    sun:'M17 12a5 5 0 1 0-10 0 5 5 0 1 0 10 0 M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1',
    sunset:'M2 18h20M6 22h12M6 15a6 6 0 0 1 12 0M12 2v3M2 8l2 2m18-2-2 2',
    terminal:'M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2z M6 9l3 3-3 3m6 0h5',
    settings:'M3 7h4m5 0h9M3 17h9m5 0h4M12 7a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0M17 17a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0',
    keyboard:'M3 5h18q2 0 2 2v10q0 2-2 2H3q-2 0-2-2V7q0-2 2-2zM5 9h.1m3.4 0h.1m3.4 0h.1m3.4 0h.1M19 9h.1M5 12h.1m3.4 0h.1m3.4 0h.1m3.4 0h.1M19 12h.1M8 15h8',
    image:'M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2M3 18l6-6 4 4 3-3 5 5M17 8a2 2 0 1 0-4 0 2 2 0 1 0 4 0',
    panes:'M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2zM11 4v16m0-8h11',
    palette:'M12 2a10 10 0 1 0 0 20c4 0-2-7 4-7h2c7 0 4-13-6-13M7 13h.5M8 8h.5M13 6h.5M17 10h.5',
  };
  const icon = window.hiokeIcon = name => name==='github' ?
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .7a11.6 11.6 0 0 0-3.66 22.61c.58.1.79-.25.79-.56v-2.16c-3.24.71-3.93-1.37-3.93-1.37-.53-1.35-1.3-1.71-1.3-1.71-1.05-.73.08-.71.08-.71 1.17.08 1.78 1.2 1.78 1.2 1.04 1.78 2.72 1.26 3.38.96.1-.75.4-1.26.74-1.55-2.59-.3-5.31-1.3-5.31-5.77 0-1.28.46-2.32 1.2-3.14-.12-.29-.52-1.48.12-3.09 0 0 .99-.32 3.2 1.19a11.2 11.2 0 0 1 5.84 0c2.22-1.51 3.2-1.19 3.2-1.19.64 1.61.24 2.8.12 3.1a4.5 4.5 0 0 1 1.2 3.13c0 4.49-2.73 5.47-5.32 5.76.42.37.79 1.08.79 2.18v3.17c0 .31.21.67.8.56A11.6 11.6 0 0 0 12 .7Z"/></svg>' :
    `<svg viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" fill="none" aria-hidden="true"><path d="${icons[name]}"/></svg>`;
  const repo='https://github.com/countradooku/hioke';
  const brand='<a class="brand" href="./"><img src="assets/mark.svg" alt="">Hioke</a>';
  const manual=$('#manual');
  const shortcut=/Mac|iPhone|iPad/.test(navigator.platform)?'⌘ K':'Ctrl K';
  $('header').innerHTML=`<nav class="wrap">${brand}
    <div class="links" id="links"><a href="guide.html">Docs</a><a href="./#features">Features</a><a href="guide.html#benchmarks">Benchmarks</a></div>
    <button class="searchopen" aria-label="Search documentation" aria-haspopup="dialog">${icon('search')}<span>Search docs</span><kbd>${shortcut}</kbd></button>
    <a class="github" href="${repo}" aria-label="GitHub repository"><b data-icon="github"></b></a>
    <button id="menu" aria-label="Menu" aria-controls="links" aria-expanded="false">${icon('menu')}</button>
  </nav>`;
  $('footer').innerHTML=`<div class="wrap">${brand}<small>Hioke 火桶 &nbsp;·&nbsp; Rust, Vulkan &amp; Metal</small><div class="navlinks"><a href="${repo}">GitHub</a><a href="${repo}/issues">Issues</a><a href="${repo}/blob/main/LICENSE">License</a></div></div>`;
  document.querySelectorAll('b[data-icon]').forEach(el=>el.innerHTML=icon(el.dataset.icon));
  $('#menu').onclick=()=>$('#menu').setAttribute('aria-expanded',String($('#links').classList.toggle('open')));
  document.addEventListener('click',e=>{
    if(!e.target.closest('#menu') && $('#links').classList.contains('open')) $('#menu').click();
  });
  const samples = document.querySelectorAll('#examples button');
  for(const item of samples)item.onclick=()=>{
    for(const other of samples)other.setAttribute('aria-pressed',String(other===item));
    $('#zoom img').src=$('#zoom').href='images/'+item.dataset.image+'.png';
    $('#zoom img').alt='Hioke '+item.firstChild.textContent;
    $('#featureLink').href='guide.html#'+item.dataset.page;
  };
  if(manual){
    const small=matchMedia('(max-width: 800px)');
    const fold=()=>$('.contents').open=!small.matches;
    small.addEventListener('change',fold);fold();
    function route(){
      const key=location.hash.slice(1);
      const target=document.getElementById(key);
      const active=target?.closest('article')||$('article');
      document.querySelectorAll('article').forEach(el=>el.hidden=el!==active);
      document.title=active.querySelector('h1').textContent+' · Hioke Docs';
      const link=$('aside a[href="#'+active.id+'"]');
      $('aside [aria-current]')?.removeAttribute('aria-current');
      link.setAttribute('aria-current','page');
      fold();
      if(!small.matches){
        const nav=$('.contents');
        const rect=link.getBoundingClientRect();
        if(rect.top<96 || rect.bottom>innerHeight-35)nav.scrollTop=link.offsetTop-nav.clientHeight/2;
      }
      if(target && target!==active && active.contains(target))target.scrollIntoView({block:'start'});
      else window.scrollTo(0,0);
    }
    window.addEventListener('hashchange',route);
    route();
    for(const block of document.querySelectorAll('pre')){
      const button=document.createElement('button');
      button.textContent='Copy';
      button.onclick=async()=>{
        const code=block.querySelector('code');
        try{await navigator.clipboard.writeText(code.textContent);button.textContent='Copied';}
        catch{getSelection().selectAllChildren(code);button.textContent='Selected';}
        setTimeout(()=>button.textContent='Copy',1500);
      };
      block.before(button);button.className='copy';
    }
    $('aside').onclick=e=>{if(e.target.closest('a') && small.matches)fold()};
  }
  const dialog=document.createElement('dialog');
  dialog.setAttribute('aria-label','Search documentation');
  dialog.innerHTML=`<form method="dialog">${icon('search')}<input type="search" placeholder="Search guides, settings and shortcuts…" aria-label="Search documentation" autocomplete="off"><button type="button">Esc</button></form><div class="results" aria-live="polite"></div>`;
  document.body.append(dialog);
  const input=$('dialog input'), results=$('.results');
  let corpus, selection;
  function refresh(){
    if(!corpus)return;
    const q=input.value.trim().toLowerCase(), terms=q.split(/\s+/);
    results.replaceChildren();selection=0;
    const rows=corpus.map(([id,name,body])=>{
      const lower=body.toLowerCase(), title=name.toLowerCase();
      let rank=0;
      for(const token of terms){
        if(title.includes(token))rank+=5;
        else if(lower.includes(token))rank++;
        else return null;
      }
      const topic=title.split(' · ')[0];
      if(q && topic===q)rank+=30;
      else if(q && topic.includes(q))rank+=15;
      const hit=lower.indexOf(q);
      const start=Math.max(0,(hit>=0?hit:lower.indexOf(terms[0]))-42);
      return {id,name,rank:rank+(hit>=0?2:0)-(id.includes('--')?1:0),summary:(start?'…':'')+body.slice(start,start+135)+'…'};
    }).filter(Boolean).sort((a,b)=>b.rank-a.rank);
    for(const row of rows.slice(0,12)){
      const a=document.createElement('a'), small=document.createElement('small');
      a.href='guide.html#'+row.id;a.textContent=row.name;small.textContent=row.summary;
      a.append(small);a.onclick=()=>dialog.close();results.append(a);
    }
    if(!rows.length)results.innerHTML='<p>No results. Try “tabs”, “Sixel” or “shell”.</p>';
    results.firstElementChild?.classList.add('active');results.scrollTop=0;
  }
  $('.searchopen').onclick=async()=>{
    dialog.showModal();input.value='';input.focus();
    if(!corpus){
      results.innerHTML='<p>Loading guides…</p>';
      try{corpus=await (await fetch('assets/search.json'+revision)).json();}
      catch{results.innerHTML='<a href="guide.html">Search is unavailable. Browse the guide →</a>';return;}
    }
    refresh();
  };
  $('dialog form').onsubmit=e=>{e.preventDefault();$('.results a.active')?.click()};
  $('dialog button').onclick=()=>dialog.close();
  dialog.onclick=e=>{if(e.target===dialog)dialog.close()};
  input.oninput=refresh;
  input.onkeydown=e=>{
    const nodes=results.querySelectorAll('a');
    if(!nodes.length || !['ArrowUp','ArrowDown'].includes(e.key))return;
    e.preventDefault();nodes[selection].classList.remove('active');
    selection=(selection+nodes.length+(e.key==='ArrowDown'?1:-1))%nodes.length;
    nodes[selection].classList.add('active');nodes[selection].scrollIntoView({block:'nearest'});
  };
  document.addEventListener('keydown',e=>{
    if(e.key==='Escape' && $('#links').classList.contains('open'))$('#menu').click();
    if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){
      e.preventDefault();if(dialog.open)dialog.close();else $('.searchopen').click();
    }
  });
})();
