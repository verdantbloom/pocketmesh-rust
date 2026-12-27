//! The editing structure: vertices, edges, loops (corners) and faces that know their neighbours. Three
//! rings tie them together: the edges around a vertex (disk), the loops around a face, and the loops of
//! different faces along one edge (radial). Any number of faces may share an edge, and an edge needs none.
//!
//! Only the functions here touch the links.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::DVec3;
use slotmap::{Key as _, SecondaryMap, SlotMap, new_key_type};

use crate::{EdgeAttrs, MeshData, pair};

new_key_type! {
    pub struct VertKey;
    pub struct EdgeKey;
    pub struct LoopKey;
    pub struct FaceKey;
}

#[derive(Clone, Debug)]
struct Vert {
    co: DVec3,
    /// Any edge of its disk ring.
    edge: Option<EdgeKey>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EdgeAttr {
    crease: f64,
    sharp: bool,
    seam: bool,
}

#[derive(Clone, Copy, Debug)]
struct DiskLink {
    next: EdgeKey,
    previous: EdgeKey,
}

#[derive(Clone, Debug)]
struct Edge {
    verts: [VertKey; 2],
    /// Neighbours in the ring around each end.
    disk: [DiskLink; 2],
    /// Any loop of its radial ring.
    first: Option<LoopKey>,
    /// Set for the edges that the file lists.
    attr: Option<EdgeAttr>,
}

#[derive(Clone, Debug)]
pub struct Loop {
    pub vert: VertKey,
    /// From this vertex to that of the next loop.
    pub edge: EdgeKey,
    pub face: FaceKey,
    pub next: LoopKey,
    previous: LoopKey,
    radial_next: LoopKey,
    radial_previous: LoopKey,
    uv: [f64; 2],
    color: [f64; 4],
}

#[derive(Clone, Debug)]
struct Face {
    first: LoopKey,
    len: usize,
    material: u32,
    smooth: bool,
}

/// Which optional lists the mesh has.
#[derive(Clone, Copy, Debug, Default)]
struct Channels {
    material: bool,
    smooth: bool,
    loose: bool,
    attrs: bool,
    crease: bool,
    sharp: bool,
    seam: bool,
    uv: bool,
    color: bool,
}

#[derive(Clone, Debug, Default)]
pub struct EditMesh {
    verts: SlotMap<VertKey, Vert>,
    edges: SlotMap<EdgeKey, Edge>,
    loops: SlotMap<LoopKey, Loop>,
    faces: SlotMap<FaceKey, Face>,
    has: Channels,
}

const SAME_ENDS: &str = "An edge needs two different vertices.";

impl EditMesh {
    // ------------------------------------------------------------------------------------------- reading

    pub fn verts(&self) -> impl Iterator<Item = VertKey> {
        self.verts.keys()
    }

    pub fn edges(&self) -> impl Iterator<Item = EdgeKey> {
        self.edges.keys()
    }

    pub fn faces(&self) -> impl Iterator<Item = FaceKey> {
        self.faces.keys()
    }

    pub fn position(&self, v: VertKey) -> DVec3 {
        self.verts[v].co
    }

    pub fn set_position(&mut self, v: VertKey, to: DVec3) {
        self.verts[v].co = to;
    }

    pub fn loop_at(&self, l: LoopKey) -> &Loop {
        &self.loops[l]
    }

    /// Edges at a vertex.
    pub fn edges_at(&self, v: VertKey) -> Vec<EdgeKey> {
        let mut out = Vec::new();
        let mut at = self.verts[v].edge;
        while let Some(e) = at {
            out.push(e);
            at = Some(self.edges[e].disk[self.end(e, v)].next).filter(|&next| next != out[0]);
        }
        out
    }

    /// Loops of a face in order.
    pub fn loops_of(&self, f: FaceKey) -> Vec<LoopKey> {
        let mut out = vec![self.faces[f].first];
        let mut l = self.loops[out[0]].next;
        while l != out[0] {
            out.push(l);
            l = self.loops[l].next;
        }
        out
    }

    /// Loops along an edge, one for each of its faces.
    pub fn loops_along(&self, e: EdgeKey) -> Vec<LoopKey> {
        let mut out = Vec::new();
        let mut at = self.edges[e].first;
        while let Some(l) = at {
            out.push(l);
            at = Some(self.loops[l].radial_next).filter(|&next| next != out[0]);
        }
        out
    }

    pub fn find_edge(&self, a: VertKey, b: VertKey) -> Option<EdgeKey> {
        self.edges_at(a).into_iter().find(|&e| self.edges[e].verts.contains(&b))
    }

    /// Which end of `e` is `v`.
    fn end(&self, e: EdgeKey, v: VertKey) -> usize {
        usize::from(self.edges[e].verts[1] == v)
    }

    // ------------------------------------------------------------------------------------------ changing

    pub fn vert_create(&mut self, co: DVec3) -> VertKey {
        self.verts.insert(Vert { co, edge: None })
    }

    /// The edge between two vertices, new when there was none.
    pub fn edge_create(&mut self, a: VertKey, b: VertKey) -> Result<EdgeKey, String> {
        if a == b {
            return Err(SAME_ENDS.into());
        }
        Ok(self.find_edge(a, b).unwrap_or_else(|| self.link_edge(a, b)))
    }

    fn link_edge(&mut self, a: VertKey, b: VertKey) -> EdgeKey {
        let verts = [a, b];
        let e = self.edges.insert_with_key(|e| Edge {
            verts,
            disk: [DiskLink { next: e, previous: e }; 2],
            first: None,
            attr: None,
        });
        for (end, v) in verts.into_iter().enumerate() {
            let Some(first) = self.verts[v].edge else {
                self.verts[v].edge = Some(e);
                continue;
            };
            // At the end of the ring, just before its first edge.
            let first_end = self.end(first, v);
            let last = self.edges[first].disk[first_end].previous;
            let last_end = self.end(last, v);
            self.edges[last].disk[last_end].next = e;
            self.edges[first].disk[first_end].previous = e;
            self.edges[e].disk[end] = DiskLink { next: first, previous: last };
        }
        e
    }

    /// A face over the given vertices, with any edges that are missing.
    pub fn face_create(&mut self, verts: &[VertKey]) -> Result<FaceKey, String> {
        if verts.len() < 3 {
            return Err(format!("A face needs at least 3 vertices, not {}.", verts.len()));
        }
        if verts.iter().collect::<HashSet<_>>().len() < verts.len() {
            return Err("A face cannot use a vertex twice.".into());
        }
        let mut edges = Vec::with_capacity(verts.len());
        for (i, &a) in verts.iter().enumerate() {
            edges.push(self.edge_create(a, verts[(i + 1) % verts.len()])?);
        }
        Ok(self.link_face(verts, &edges))
    }

    fn link_face(&mut self, verts: &[VertKey], edges: &[EdgeKey]) -> FaceKey {
        let n = verts.len();
        let face = self.faces.insert(Face { first: LoopKey::null(), len: n, material: 0, smooth: false });
        let mut loops = Vec::with_capacity(n);
        for (&vert, &edge) in verts.iter().zip(edges) {
            let l = self.loops.insert_with_key(|l| Loop {
                vert,
                edge,
                face,
                next: l,
                previous: l,
                radial_next: l,
                radial_previous: l,
                uv: [0.0; 2],
                color: [1.0; 4],
            });
            if let Some(first) = self.edges[edge].first {
                let last = self.loops[first].radial_previous;
                self.loops[last].radial_next = l;
                self.loops[first].radial_previous = l;
                self.loops[l].radial_next = first;
                self.loops[l].radial_previous = last;
            } else {
                self.edges[edge].first = Some(l);
            }
            loops.push(l);
        }
        for i in 0..n {
            self.loops[loops[i]].next = loops[(i + 1) % n];
            self.loops[loops[i]].previous = loops[(i + n - 1) % n];
        }
        self.faces[face].first = loops[0];
        face
    }

    /// Removes a face. Its edges and vertices stay.
    pub fn face_kill(&mut self, f: FaceKey) {
        for l in self.loops_of(f) {
            let Loop { edge, radial_next, radial_previous, .. } = self.loops[l];
            if radial_next == l {
                self.edges[edge].first = None;
            } else {
                self.loops[radial_previous].radial_next = radial_next;
                self.loops[radial_next].radial_previous = radial_previous;
                self.edges[edge].first = Some(radial_next);
            }
            self.loops.remove(l);
        }
        self.faces.remove(f);
    }

    /// Removes an edge and every face on it. Its vertices stay.
    pub fn edge_kill(&mut self, e: EdgeKey) {
        while let Some(l) = self.edges[e].first {
            self.face_kill(self.loops[l].face);
        }
        for (end, v) in self.edges[e].verts.into_iter().enumerate() {
            let DiskLink { next, previous } = self.edges[e].disk[end];
            if next == e {
                self.verts[v].edge = None;
                continue;
            }
            let (next_end, previous_end) = (self.end(next, v), self.end(previous, v));
            self.edges[next].disk[next_end].previous = previous;
            self.edges[previous].disk[previous_end].next = next;
            self.verts[v].edge = Some(next);
        }
        self.edges.remove(e);
    }

    /// Removes a vertex and everything on it.
    pub fn vert_kill(&mut self, v: VertKey) {
        while let Some(e) = self.verts[v].edge {
            self.edge_kill(e);
        }
        self.verts.remove(v);
    }

    /// Gives `to` the material and shading of `from`, and its corners the values of the given corners.
    pub fn copy_face_attributes(&mut self, from: FaceKey, to: FaceKey, corners: &[LoopKey]) {
        let Face { material, smooth, .. } = self.faces[from];
        self.faces[to].material = material;
        self.faces[to].smooth = smooth;
        for (l, &source) in self.loops_of(to).into_iter().zip(corners) {
            let Loop { uv, color, .. } = self.loops[source];
            self.loops[l].uv = uv;
            self.loops[l].color = color;
        }
    }

    pub fn copy_edge_attributes(&mut self, from: EdgeKey, to: EdgeKey) {
        self.edges[to].attr = self.edges[from].attr;
    }

    // -------------------------------------------------------------------------------------------- lists

    /// Keys come out in the order of the lists.
    pub fn from_data(data: &MeshData) -> Result<Self, String> {
        let mut m = Self::default();
        let keys: Vec<VertKey> = data.positions.iter().map(|&p| m.vert_create(p)).collect();
        let key = |v: u32| keys.get(v as usize).copied().ok_or_else(|| format!("There is no vertex {v}."));
        // Looking edges up around a vertex would be slow where very many meet.
        let mut known: HashMap<[u32; 2], EdgeKey> = HashMap::new();
        let mut edge = |m: &mut Self, a: u32, b: u32| -> Result<EdgeKey, String> {
            if a == b {
                return Err(SAME_ENDS.into());
            }
            let (ka, kb) = (key(a)?, key(b)?);
            Ok(*known.entry(pair(a, b)).or_insert_with(|| m.link_edge(ka, kb)))
        };
        let mut c = 0;
        for (f, face) in data.faces().enumerate() {
            if face.iter().collect::<HashSet<_>>().len() < face.len().max(3) {
                return Err(format!("Face {f} needs at least 3 vertices, all different."));
            }
            let mut verts = Vec::with_capacity(face.len());
            let mut edges = Vec::with_capacity(face.len());
            for (i, &v) in face.iter().enumerate() {
                verts.push(key(v)?);
                edges.push(edge(&mut m, v, face[(i + 1) % face.len()])?);
            }
            let k = m.link_face(&verts, &edges);
            m.faces[k].material = data.material_of(f);
            m.faces[k].smooth = data.face_smooth.as_ref().is_some_and(|s| s[f]);
            for l in m.loops_of(k) {
                if let Some(uv) = &data.uv0 {
                    m.loops[l].uv = uv[c];
                }
                if let Some(color) = &data.color0 {
                    m.loops[l].color = color[c];
                }
                c += 1;
            }
        }
        for &[a, b] in data.loose_edges.iter().flat_map(|l| l.iter()) {
            edge(&mut m, a, b)?;
        }
        m.has = Channels {
            material: data.face_material.is_some(),
            smooth: data.face_smooth.is_some(),
            loose: data.loose_edges.is_some(),
            uv: data.uv0.is_some(),
            color: data.color0.is_some(),
            ..Channels::default()
        };
        if let Some(attrs) = &data.edge_attrs {
            m.has.attrs = true;
            m.has.crease = attrs.crease.is_some();
            m.has.sharp = attrs.sharp.is_some();
            m.has.seam = attrs.seam.is_some();
            for (i, &[a, b]) in attrs.edges.iter().enumerate() {
                // Values for an edge that does not exist mean nothing.
                if let Some(&e) = known.get(&pair(a, b)) {
                    m.edges[e].attr = Some(EdgeAttr {
                        crease: attrs.crease.as_ref().map_or(0.0, |v| v[i]),
                        sharp: attrs.sharp.as_ref().is_some_and(|v| v[i]),
                        seam: attrs.seam.as_ref().is_some_and(|v| v[i]),
                    });
                }
            }
        }
        Ok(m)
    }

    pub fn to_data(&self) -> MeshData {
        self.to_data_with(&[]).0
    }

    /// The mesh as lists, and where the given faces ended up.
    pub fn to_data_with(&self, wanted: &[FaceKey]) -> (MeshData, Vec<u32>) {
        let mut index: SecondaryMap<VertKey, u32> = SecondaryMap::new();
        for (i, v) in self.verts.keys().enumerate() {
            index.insert(v, i as u32);
        }
        let mut place: SecondaryMap<FaceKey, u32> = SecondaryMap::new();
        let (mut sizes, mut corners, mut uv, mut color) = (vec![], vec![], vec![], vec![]);
        for (i, (k, face)) in self.faces.iter().enumerate() {
            place.insert(k, i as u32);
            sizes.push(face.len as u32);
            for l in self.loops_of(k) {
                let l = &self.loops[l];
                corners.push(index[l.vert]);
                uv.push(l.uv);
                color.push(l.color);
            }
        }
        let loose: Vec<[u32; 2]> =
            self.edges.values().filter(|e| e.first.is_none()).map(|e| e.verts.map(|v| index[v])).collect();
        let edge_attrs = self.has.attrs.then(|| {
            let mut list: Vec<([u32; 2], EdgeAttr)> = self
                .edges
                .values()
                .filter_map(|e| Some((pair(index[e.verts[0]], index[e.verts[1]]), e.attr?)))
                .collect();
            list.sort_unstable_by_key(|(edge, _)| *edge);
            Arc::new(EdgeAttrs {
                edges: list.iter().map(|(e, _)| *e).collect(),
                crease: self.has.crease.then(|| list.iter().map(|(_, a)| a.crease).collect()),
                sharp: self.has.sharp.then(|| list.iter().map(|(_, a)| a.sharp).collect()),
                seam: self.has.seam.then(|| list.iter().map(|(_, a)| a.seam).collect()),
            })
        });
        let faces = || self.faces.values();
        let data = MeshData {
            positions: Arc::new(self.verts.values().map(|v| v.co).collect()),
            face_sizes: Arc::new(sizes),
            corners: Arc::new(corners),
            face_material: self.has.material.then(|| Arc::new(faces().map(|f| f.material).collect())),
            face_smooth: self.has.smooth.then(|| Arc::new(faces().map(|f| f.smooth).collect())),
            loose_edges: (self.has.loose || !loose.is_empty()).then(|| Arc::new(loose)),
            edge_attrs,
            uv0: self.has.uv.then(|| Arc::new(uv)),
            color0: self.has.color.then(|| Arc::new(color)),
        };
        (data, wanted.iter().filter_map(|&f| place.get(f).copied()).collect())
    }

    // ----------------------------------------------------------------------------------------- checking

    /// Checks every link. An error here is a mistake in this file, never in the user's work.
    pub fn validate(&self) -> Result<(), String> {
        fn check(ok: bool, what: &str) -> Result<(), String> {
            if ok { Ok(()) } else { Err(format!("Broken mesh: {what}.")) }
        }
        let mut at_vert: SecondaryMap<VertKey, usize> = SecondaryMap::new();
        let mut on_edge: SecondaryMap<EdgeKey, usize> = SecondaryMap::new();
        let mut pairs = HashSet::new();
        for (k, e) in &self.edges {
            let [a, b] = e.verts;
            check(a != b, "an edge joins a vertex to itself")?;
            check(self.verts.contains_key(a) && self.verts.contains_key(b), "an edge has lost a vertex")?;
            check(pairs.insert((a.min(b), a.max(b))), "two edges join the same vertices")?;
            for v in e.verts {
                at_vert.insert(v, at_vert.get(v).unwrap_or(&0) + 1);
            }
            on_edge.insert(k, 0);
        }
        let mut corners = 0;
        for (k, f) in &self.faces {
            check(f.len >= 3, "a face has fewer than 3 corners")?;
            corners += f.len;
            let mut seen = HashSet::new();
            let mut l = f.first;
            for _ in 0..f.len {
                let this = self.loops.get(l).ok_or("Broken mesh: a face has lost a loop.")?;
                let next = self.loops.get(this.next).ok_or("Broken mesh: a loop has lost the next one.")?;
                check(this.face == k && next.previous == l, "the loops of a face disagree")?;
                let edge = self.edges.get(this.edge).ok_or("Broken mesh: a loop has lost its edge.")?;
                let joined = edge.verts.contains(&this.vert) && edge.verts.contains(&next.vert);
                check(joined && this.vert != next.vert, "a loop is on the wrong edge")?;
                on_edge[this.edge] += 1;
                check(seen.insert(this.vert), "a face uses a vertex twice")?;
                l = this.next;
            }
            check(l == f.first, "the ring of a face has another length")?;
        }
        check(corners == self.loops.len(), "a loop has no face")?;
        for (k, e) in &self.edges {
            check(e.first.is_some() == (on_edge[k] > 0), "an edge does not know its faces")?;
            let Some(first) = e.first else { continue };
            let mut l = first;
            for i in 0..on_edge[k] {
                check(i == 0 || l != first, "the ring along an edge is too short")?;
                let this = self.loops.get(l).ok_or("Broken mesh: an edge has lost a loop.")?;
                let next = self.loops.get(this.radial_next).ok_or("Broken mesh: an edge has lost a loop.")?;
                check(this.edge == k && next.radial_previous == l, "the loops along an edge disagree")?;
                l = this.radial_next;
            }
            check(l == first, "the ring along an edge is too long")?;
        }
        for (k, v) in &self.verts {
            let count = at_vert.get(k).copied().unwrap_or(0);
            check(v.edge.is_some() == (count > 0), "a vertex does not know its edges")?;
            let Some(first) = v.edge else { continue };
            let mut e = first;
            for i in 0..count {
                check(i == 0 || e != first, "the ring around a vertex is too short")?;
                let this = self.edges.get(e).ok_or("Broken mesh: a vertex has lost an edge.")?;
                check(this.verts.contains(&k), "the ring around a vertex leaves it")?;
                let next = this.disk[self.end(e, k)].next;
                let back = self.edges.get(next).ok_or("Broken mesh: a vertex has lost an edge.")?;
                check(back.disk[self.end(next, k)].previous == e, "the edges around a vertex disagree")?;
                e = next;
            }
            check(e == first, "the ring around a vertex is too long")?;
        }
        Ok(())
    }
}
