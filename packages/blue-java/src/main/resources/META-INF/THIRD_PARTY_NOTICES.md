# Java helper third-party notices

Blue-owned Java source is EPL-2.0. The shaded JAR includes separately licensed libraries; its overall contents are mixed-license.

| Component                                                                                       | Version                                        | License                                        |
| ----------------------------------------------------------------------------------------------- | ---------------------------------------------- | ---------------------------------------------- |
| Clojure, spec.alpha, core.specs.alpha                                                           | 1.12.0, 0.5.238, 0.4.74                        | EPL-1.0                                        |
| Pomegranate, dynapath                                                                           | 1.1.0, 1.0.0                                   | EPL-1.0                                        |
| JeroMQ                                                                                          | 0.6.0                                          | MPL-2.0                                        |
| jnacl                                                                                           | 1.0.0; Copyright (c) 2011 Neil Alexander T.    | BSD-2-Clause                                   |
| Jackson databind, core, annotations                                                             | 2.21.7, 2.21.7, 2.21                           | Apache-2.0                                     |
| Maven Resolver provider, Maven model/model-builder/artifact/builder-support/repository-metadata | 3.5.3                                          | Apache-2.0                                     |
| Maven Resolver API/SPI/util/impl; file/http/wagon transports; basic connector                   | 1.1.1; 1.0.3                                   | Apache-2.0                                     |
| Maven Wagon provider/http/http-shared                                                           | 3.0.0                                          | Apache-2.0                                     |
| Plexus interpolation, component annotations, utils                                              | 1.24, 1.7.1, 3.1.0                             | Apache-2.0                                     |
| Guava; javax.inject                                                                             | 20.0; 1                                        | Apache-2.0                                     |
| Apache Commons Lang, IO, Logging, Codec                                                         | 3.5, 2.5, 1.2, 1.9                             | Apache-2.0                                     |
| Apache HttpClient, HttpCore                                                                     | 4.5.3, 4.4.6                                   | Apache-2.0                                     |
| jsoup                                                                                           | 1.7.2; Copyright (c) 2009–2013 Jonathan Hedley | MIT                                            |
| SLF4J API and jcl-over-slf4j                                                                    | 1.6.2; Copyright (c) 2004–2008 QOS.ch          | MIT                                            |
| Jython                                                                                          | 2.7.4                                          | Python Software Foundation and Jython licenses |
| PMask Python library                                                                            | Copyright 2000 Maurizio Umberto Puxeddu        | GPL-2.0-or-later                               |
| `blue/orchestra` Python library                                                                 | legacy Blue source                             | GPL-2.0-or-later                               |
| wxPython/PyCrust `introspect.py`                                                                | based on Patrick K. O'Brien's version 1.62     | wxWindows Library Licence 3.1                  |

Blue helper [Java sources](source/java), the [Maven build descriptor](source/pom.xml)
and the [EPL-2.0 license](source/LICENSE) accompany the distribution.

See the dependency license texts for [EPL-1.0](licenses/EPL-1.0.txt),
[MPL-2.0](licenses/MPL-2.0.txt), [BSD-2-Clause](licenses/BSD-2-Clause.txt),
[Apache-2.0](licenses/Apache-2.0.txt), [jsoup](licenses/jsoup-MIT.txt),
[SLF4J](licenses/slf4j-MIT.txt) and [Jython](licenses/Jython-LICENSE.txt).
The accompanying Python sources retain the license texts for
[PMask](pythonLib/blue/pmask/COPYING), [Blue Orchestra](pythonLib/blue/orchestra/COPYING)
and [PyCrust introspection](pythonLib/blue/jythonconsole/COPYING).
Dependency notices are also retained inside the JAR under `META-INF/` and `licenses/`.
