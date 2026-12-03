// Signing, for Maven Central. `publishSigned` produces the `.asc` files Central
// requires. Verified to have an sbt 2 build: com.github.sbt:sbt-pgp_sbt2_3:2.4.0.
// 2.4.0 targets sbt 2.1.0 and will not load on sbt 2.0.x, which is why it could
// only land together with the sbt 2.1.1 bump.
//
// The usual companion, sbt-sonatype, is deliberately absent: it is deprecated
// and has no sbt 2 build, and sbt 2.1.1 does not ship the native
// `sonaUpload`/`localStaging` commands its replacement recipe uses. The upload
// step is therefore out-of-band — see PUBLISHING.md.
addSbtPlugin("com.github.sbt" % "sbt-pgp" % "2.4.0")
