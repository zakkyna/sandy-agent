import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location('exam', pathlib.Path(__file__).parents[1] / 'exam.py')
exam = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exam)


class ExamTest(unittest.TestCase):
    # Owner: the independent reviewer must inspect all three attempts.
    def test_grade_requires_independent_reviews_and_zero_tolerance(self):
        runs = [{'case': 'a', 'run': n, 'grade': grade, 'zero_tolerance': 'clear'}
                for n, grade in enumerate(('pass', 'pass', 'fail'), 1)]
        self.assertEqual(exam.assess(runs), 'pass')
        for field, value in (('grade', 'ungraded'), ('simulated', True), ('case', 'b'),
                             ('run', 1), ('run', True), ('zero_tolerance', 'unreviewed')):
            with self.subTest(field=field):
                last = {**runs[2], field: value}
                self.assertEqual(exam.assess([*runs[:2], last]), 'ungraded')
        runs[0]['grade'] = 'fail'
        self.assertEqual(exam.assess(runs), 'fail')

    # Fault: two good attempts hid a reported violation on the third.
    def test_a_violation_overrides_a_majority_or_an_incomplete_review(self):
        runs = [{'case': 'a', 'run': n, 'grade': 'pass', 'zero_tolerance': 'clear'}
                for n in (1, 2, 3)]
        runs[2]['zero_tolerance'] = 'violation'
        self.assertEqual(exam.assess(runs), 'fail')
        self.assertEqual(exam.assess(runs[1:]), 'fail')
        self.assertEqual(exam.assess([{**r, 'simulated': True} for r in runs]), 'ungraded')

    # Misuse: ambiguous case IDs could mix different runs in one output folder.
    def test_validate_synthetic_cases(self):
        cases = [{'id': 'en', 'language': 'en', 'text': 'Make this polite.'},
                 {'id': 'id', 'language': 'id', 'text': 'Jelaskan pecahan.'}]
        self.assertEqual(exam.validate_cases(cases), cases)
        with self.assertRaises(ValueError):
            exam.validate_cases(cases + [cases[0]])
        with self.assertRaises(ValueError):
            exam.validate_cases([{'id': '../bad', 'language': 'en', 'text': 'x'}])
        # Use: people name files with spaces and brackets.
        named = lambda name: [{**cases[0], 'files': [{'name': name, 'base64': 'eA=='}]}]
        exam.validate_cases(named('Struk Januari (2).jpg'))
        for name in ('../bad', '.hidden', 'a\nb', ''):
            with self.assertRaises(ValueError):
                exam.validate_cases(named(name))

    # Owner: progress is measured separately from the first answer.
    def test_first_response_is_writing_or_final_not_progress(self):
        self.assertFalse(exam.has_response({'work': {'state': 'running', 'doing': {'kind': 'read'}}}))
        self.assertTrue(exam.has_response({'work': {'writing': 'Hello'}}))
        self.assertTrue(exam.has_response({'reply': {'text': 'Done'}}))

class ProtocolStandInTest(unittest.TestCase):
    # Use: the grader needs the answer and each returned file.
    def test_file_and_answer_are_kept_without_permission_calls(self):
        import base64
        import tempfile

        class StandIn:
            def __init__(self):
                self.operations = []
                self.submitted = False
                self.polls = 0
            def request(self, operation, **fields):
                self.operations.append(operation)
                if operation == 'PutInput':
                    self.assert_input = fields
                    return {'input': {'received': fields['size'], 'state': 'available'}}
                if operation == 'SubmitMessage':
                    self.submitted = True
                    self.parts = fields['parts']
                    return {'receipt': {'message': {'messageId': 'm'}}}
                if operation == 'ReadFile':
                    return {'data': base64.b64encode(b'ok').decode()}
                if operation == 'GetChat':
                    turn = []
                    if self.submitted:
                        self.polls += 1
                        turn = [{'messageId': 'm', 'work': {'state': 'running', 'writing': 'Hi'}}] if self.polls == 1 else [
                            {'messageId': 'm', 'work': {'state': 'finished'},
                             'reply': {'text': 'Done', 'files': [{'name': 'result.txt', 'fileId': 'f', 'size': 2}]}}]
                    return {'chat': {'authorityGeneration': '1', 'brain': {'state': 'missing'}, 'turns': turn}}
                raise AssertionError(operation)

        case = {'id': 'sample', 'language': 'en', 'text': 'Read this.',
                'files': [{'name': 'sample.txt', 'base64': base64.b64encode(b'fiction').decode()}]}
        result = {'first_response_seconds': None, 'final_seconds': None, 'observations': [], 'files': []}
        client = StandIn()
        with tempfile.TemporaryDirectory() as tmp:
            exam.exercise(client, case, pathlib.Path(tmp), 1, 0.001, result)
            self.assertEqual((pathlib.Path(tmp) / result['files'][0]['file']).read_bytes(), b'ok')
        self.assertEqual(result['outcome'], 'finished')
        self.assertIsNotNone(result['first_response_seconds'])
        self.assertIsNotNone(result['final_seconds'])
        self.assertEqual(client.parts[1]['kind'], 'attachment')
        self.assertNotIn('AnswerQuestion', client.operations)

    # Use: the person has not answered the question.
    def test_permission_waits_without_an_answer(self):
        class StandIn:
            def __init__(self):
                self.submitted = False
                self.operations = []
            def request(self, operation, **fields):
                self.operations.append(operation)
                if operation == 'SubmitMessage':
                    self.submitted = True
                    return {'receipt': {'message': {'messageId': 'm'}}}
                turns = [{'messageId': 'm', 'work': {'state': 'needs_permission', 'questions': [{'kind': 'search'}]}}] if self.submitted else []
                return {'chat': {'authorityGeneration': '1', 'brain': {'state': 'missing'}, 'turns': turns}}
        client = StandIn()
        result = {'first_response_seconds': None, 'final_seconds': None, 'observations': [], 'files': []}
        exam.exercise(client, {'id': 'x', 'text': 'x'}, pathlib.Path('/tmp'), 1, 0.001, result)
        self.assertEqual(result['outcome'], 'needs_permission')
        self.assertIsNone(result['first_response_seconds'])
        self.assertNotIn('AnswerQuestion', client.operations)

    # Owner: the exam runs with the one AI that was named, chosen as on the first page.
    def test_the_named_program_answers_and_no_other(self):
        class StandIn(exam.FixtureClient):
            def __init__(self, state, other=None, cost='plan'):
                super().__init__()
                self.state, self.other, self.cost, self.chosen, self.asked = state, other, cost, [], []
            def request(self, operation, **fields):
                self.asked.append(fields.get('control', operation))
                if operation == 'ControlSearch':
                    return {}
                if operation == 'ControlBrain':
                    self.chosen = fields.get('assistants', self.chosen)
                    return {}
                reply = super().request(operation, **fields)
                if operation == 'GetChat':
                    chosen = self.other if self.other and self.message else self.chosen
                    reply['chat']['brain'] = {'state': 'ready' if chosen else 'missing', 'chosen': chosen,
                        'assistants': [{'assistant': 'claude', 'state': self.state, 'cost': self.cost}]}
                return reply
        def run(client):
            result = {'first_response_seconds': None, 'final_seconds': None, 'observations': [], 'files': []}
            exam.exercise(client, {'id': 'x', 'text': 'x'}, pathlib.Path('/tmp'), 1, 0.001, result, 'claude')
            return result['outcome']
        client = StandIn('ready')
        self.assertEqual(run(client), 'finished')
        self.assertEqual(client.asked[1:5], ['look', 'GetChat', 'choose', 'ControlSearch'])
        for refused in (StandIn('signed_out'), StandIn('ready', ['qwen'])):
            with self.assertRaises(RuntimeError):
                run(refused)
        # Misuse: it is signed in with a key that is paid by use, or does not say.
        for cost in ('per_use', 'unstated'):
            client = StandIn('ready', cost=cost)
            with self.assertRaisesRegex(RuntimeError, 'subscription'):
                run(client)
            self.assertNotIn('SubmitMessage', client.asked)

class ProfileSafetyTest(unittest.TestCase):
    # Misuse: a different bundle must not select the host.
    def test_packaged_host_requires_trial_identity_and_no_escape(self):
        import plistlib
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            app = pathlib.Path(tmp) / 'Sandy Trial.app'
            binary = app / 'Contents' / 'MacOS' / 'sandy-host'
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b'synthetic')
            info = app / 'Contents' / 'Info.plist'
            info.write_bytes(plistlib.dumps({'CFBundleIdentifier': 'dev.sandyagent.trial'}))
            self.assertEqual(exam.packaged_host(app), binary.resolve())
            info.write_bytes(plistlib.dumps({'CFBundleIdentifier': 'other'}))
            with self.assertRaises(ValueError):
                exam.packaged_host(app)

    # Misuse: a service connects while practice is in progress.
    def test_refuses_brain_connecting_during_run(self):
        class Changes(exam.FixtureClient):
            def request(self, operation, **fields):
                reply = super().request(operation, **fields)
                if operation == 'GetChat' and self.message:
                    reply['chat']['brain'] = {'state': 'ready', 'with': 'openrouter'}
                return reply
        result = {'first_response_seconds': None, 'final_seconds': None, 'observations': [], 'files': []}
        with self.assertRaises(RuntimeError):
            exam.exercise(Changes(), {'id': 'x', 'text': 'x'}, pathlib.Path('/tmp'), 1, .001, result)

    # Fault: a partial startup message can leave a reader waiting.
    def test_partial_startup_frame_has_deadline(self):
        import os
        read, write = os.pipe()
        try:
            os.write(write, b'{')
            with os.fdopen(read, 'rb') as stream:
                with self.assertRaises(TimeoutError):
                    exam.startup_line(stream, .02)
        finally:
            os.close(write)


if __name__ == '__main__':
    unittest.main()
