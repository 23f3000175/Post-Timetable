import http from 'node:http';
export const log = [];
export const st = { videos: {}, fail: {}, dropFinal: null, lockYT: false, put: 0, xrefresh: 0 };
let n = 0;
http.createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const body = Buffer.concat(chunks);
    const u = new URL(req.url, 'http://m');
    const p = u.pathname;
    const J = (o, s = 200, h = {}) => {
        res.writeHead(s, { 'Content-Type': 'application/json', ...h });
        res.end(JSON.stringify(o));
    };
    if (p === '/__') {
        if (req.method === 'POST') {
            Object.assign(st, JSON.parse(body));
            return J({});
        }
        return J({ log, st });
    }
    if (st.down) return req.socket.destroy();
    if (p === '/net') return J({});
    const isBin = /upload|photos|videos|append/.test(p) && !/initialize|finalize/.test(p);
    log.push({
        m: req.method,
        p,
        q: u.search,
        len: body.length,
        h: { range: req.headers['content-range'], auth: req.headers.authorization, off: req.headers.offset, fs: req.headers.file_size },
        b: body.length > 9000 ? 'bin' : body.toString(),
    });
    for (const k of Object.keys(st.fail))
        if (p.includes(k) && st.fail[k] > 0) {
            st.fail[k]--;
            return J({ error: { message: 'boom', is_transient: true } }, 500);
        }
    if (st.dropFinal && p.includes(st.dropFinal)) {
        return req.socket.destroy();
    }
    if (p === '/gtoken') return J({ access_token: 'g1', expires_in: 3600 });
    if (p === '/upload/youtube/v3/videos' && req.method === 'POST') {
        const id = 'vid' + ++n;
        st.videos[id] = { ...JSON.parse(body).status };
        st['s' + id] = { size: +req.headers['x-upload-content-length'], got: 0 };
        return J({}, 200, { Location: 'http://127.0.0.1:9100/sess/' + id });
    }
    if (p.startsWith('/sess/')) {
        const id = p.slice(6),
            s = st['s' + id];
        const r = /bytes (\d+)-/.exec(req.headers['content-range']);
        if (st.downAt && st.put + 1 === st.downAt) {
            st.put++;
            st.downAt = 0;
            st.down = true;
            return req.socket.destroy();
        }
        if (++st.put === 2) {
            return req.socket.destroy();
        }
        if (r) {
            if (+r[1] !== s.got) return J({ error: { message: 'bad offset ' + r[1] + ' vs ' + s.got } }, 400);
            s.got += body.length;
        }
        if (s.got >= s.size) return J({ id });
        res.writeHead(308, s.got ? { Range: 'bytes=0-' + (s.got - 1) } : {});
        return res.end();
    }
    if (p === '/youtube/v3/videos' && req.method === 'GET') {
        const id = u.searchParams.get('id');
        const v = st.videos[id];
        if (!v) return J({ items: [] });
        let ps = v.privacyStatus;
        if (v.publishAt && new Date(v.publishAt) <= Date.now()) ps = 'public';
        if (st.lockYT) ps = 'private';
        return J({ items: [{ status: { privacyStatus: ps } }] });
    }
    if (p === '/youtube/v3/videos' && req.method === 'PUT') {
        const b = JSON.parse(body);
        st.videos[b.id] = b.status;
        return J({ id: b.id });
    }
    if (p.endsWith('/oauth/access_token')) return J({ access_token: 'long' });
    if (p.endsWith('/me/accounts'))
        return J({
            data: [
                { id: 'pg1', name: 'Story House', access_token: 'ptok', instagram_business_account: { id: 'ig1', username: 'storyhouse' } },
                { id: 'pg2', name: 'Riftbreak', access_token: 'ptok2' },
            ],
        });
    if (p.endsWith('/photos')) return J({ id: 'ph' + ++n });
    if (/\/ph\d+$/.test(p))
        return J({
            images: [
                { width: 320, source: 'http://cdn/s.jpg' },
                { width: 1200, source: 'http://cdn/l.jpg' },
            ],
        });
    if (p.endsWith('/feed') || p.endsWith('/videos')) {
        const id = 'pg1_' + ++n;
        const t = body.toString('latin1');
        const f = p.endsWith('/feed')
            ? new URLSearchParams(body.toString())
            : { get: k => (new RegExp('name="' + k + '"\\r\\n\\r\\n([^\\r]*)').exec(t) || [])[1] };
        (st.fb ??= {})[id] = { at: +f.get('scheduled_publish_time') || 0, pub: f.get('published') !== 'false', msg: f.get('message') || f.get('description') };
        return J({ id });
    }
    {
        const m = /\/(pg1_\d+)$/.exec(p);
        if (m) {
            const q = st.fb?.[m[1]];
            if (!q) return J({ error: { message: 'gone', code: 100 } }, 400);
            if (req.method === 'GET') return J({ is_published: q.pub, published: q.pub });
            if (req.method === 'DELETE') {
                delete st.fb[m[1]];
                return J({ success: true });
            }
            q.at = +new URLSearchParams(body.toString()).get('scheduled_publish_time');
            return J({ success: true });
        }
    }
    if (p.endsWith('/ig1/media')) {
        const id = 'c' + ++n;
        return J({ id, uri: 'http://127.0.0.1:9100/ig-api-upload/v25.0/' + id });
    }
    if (p.startsWith('/ig-api-upload')) return J({ success: true });
    if (/\/c\d+$/.test(p)) return J({ status_code: (st['k' + p] = (st['k' + p] || 0) + 1) > 1 ? 'FINISHED' : 'IN_PROGRESS' });
    if (p.endsWith('/media_publish')) return J({ id: 'igm' + ++n });
    if (/\/igm\d+$/.test(p)) return J({ permalink: 'https://www.instagram.com/p/abc/' });
    if (p === '/2/oauth2/token') {
        st.xrefresh++;
        return J({ access_token: 'x2', refresh_token: 'r2', expires_in: 7200 });
    }
    if (p.endsWith('/initialize')) return J({ data: { id: 'm' + ++n } });
    if (p.endsWith('/append')) return res.writeHead(204).end();
    if (p.endsWith('/finalize')) return J({ data: { id: 'm', processing_info: { state: 'pending', check_after_secs: 1 } } });
    if (p === '/2/media/upload') return J({ data: { processing_info: { state: 'succeeded' } } });
    if (p === '/2/tweets') return J({ data: { id: 't' + ++n } }, 201);
    if (p === '/youtube/v3/channels') return J({ items: [{ snippet: { title: 'Story House' } }] });
    if (p === '/2/users/me') return J({ data: { username: 'storyhouse' } });
    J({ error: { message: 'unknown ' + p } }, 404);
})
    .on('connection', s => s.setKeepAlive(true))
    .listen(9100, '127.0.0.1');
