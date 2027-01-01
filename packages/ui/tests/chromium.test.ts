import { testFile } from './file';
import { testGrid } from './grid';
import { testSizes } from './sizes';

testGrid('chromium');
testFile('chromium');
// Of the screens, and of the zoom of VS Code from -2 to 4.
testSizes('chromium', [0.694, 1, 1.25, 1.5, 2, 2.074]);
