<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { useModel } from '../../composables/useModel'
import InputLabel from '../ui/InputLabel.vue'
import InputError from '../ui/InputError.vue'
import TextInput from '../ui/TextInput.vue'

defineOptions({ inheritAttrs: false })

/** A label, a text input bound to a screen property and its errors — one row of a profile form. */
const props = withDefaults(defineProps<{ name: string; label: string; id?: string | null; type?: string }>(), { id: null, type: 'text' })

const screen = useScreen()
const model = useModel<string>(props.name)
</script>

<template>
    <div>
        <InputLabel :for="id ?? name" :value="label" />
        <TextInput v-model="model" v-bind="$attrs" :id="id ?? name" :name="name" :type="type" class="mt-1 block w-full" />
        <InputError :messages="screen.errors.value[name] ?? null" class="mt-2" />
    </div>
</template>
