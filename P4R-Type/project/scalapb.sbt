addSbtPlugin("com.thesamet" % "sbt-protoc" % "1.1.0-RC3")

// These two move TOGETHER or not at all, and sbt will not let you forget it:
// both sides of the codegen chain resolve protoc-bridge_3, and early-semver
// treats 0.9.10 and 0.10.0 as binary incompatible, so a one-sided bump fails
// while LOADING THE PROJECT DEFINITION -- before any source is compiled.
//
// Measured on the two single-sided pull requests, which are mirror images:
//
//   #39  sbt-protoc 1.1.0-RC3 + compilerplugin alpha.6
//        sbt-protoc -> bridge 0.10.0   vs   protoc-gen 0.9.10 -> bridge 0.9.10
//   #40  sbt-protoc 1.1.0-RC2 + compilerplugin alpha.8
//        sbt-protoc -> bridge 0.9.10   vs   protoc-gen 0.10.0 -> bridge 0.10.0
//
// Either way: "protoc-bridge_3:0.10.0 (early-semver) is selected over 0.9.10".
// Paired, both sides ask for 0.10.0 and the conflict is gone:
//
//   sbt-protoc 1.1.0-RC3            -> protoc-bridge_3 0.10.0
//   compilerplugin 1.0.0-alpha.8    -> protoc-gen_3 0.10.0 -> protoc-bridge_3 0.10.0
//
// ScalaPB 1.0.0-alpha.x remains the only line whose codegen chain matches
// sbt-protoc's sbt2 build; ScalaPB 0.11.x pulls protoc-bridge_2.13 and fails to
// load under sbt 2. The bridge version in that sentence is now 0.10.0.
libraryDependencies += "com.thesamet.scalapb" %% "compilerplugin" % "1.0.0-alpha.8"
