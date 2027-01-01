import { testFile } from './file';
import { testGrid } from './grid';
import { testSizes } from './sizes';

testGrid('firefox');
testFile('firefox');
testSizes('firefox', [1, 1.5]);
